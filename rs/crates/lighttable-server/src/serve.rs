//! One pod from start to end.

use std::{sync::Arc, time::Duration};

use lighttable_core::directory::Directory;
use lighttable_db::{Cipher, Db};
use lighttable_directory::{Cached, Graph, Sample, tokens};
use lighttable_store::Store;
use tokio::{net::TcpListener, sync::Semaphore};
use tokio_util::sync::CancellationToken;

use crate::{
    AppState, UPLOADS_AT_ONCE, app,
    config::{self, Config, SignIn},
    identity::Authenticator,
    mcp, worker,
};

type Failure = Box<dyn std::error::Error + Send + Sync>;

/// Who there is when nobody signs in and no file says it.
const ALONE: &str =
    r#"{"people": [{"id": "developer", "name": "Developer", "is_admin": true}], "groups": []}"#;

/// Runs until the process is told to stop.
pub async fn run() -> Result<(), Failure> {
    let config = Config::from_env()?;
    let sample = Sample::from_json(&match &config.sign_in {
        SignIn::Open {
            directory_file: Some(file),
        } => std::fs::read_to_string(file).map_err(|error| format!("DIRECTORY_FILE: {error}"))?,
        _ => ALONE.to_owned(),
    })?;
    let directory: Arc<dyn Directory> = if config.is_open() {
        tracing::warn!("SIGN_IN=open: whoever reaches this server can be anybody");
        Arc::new(sample.clone())
    } else {
        Arc::new(Cached::new(Graph::new(tokens::from_env()?)?))
    };
    let cipher = Cipher::from_base64(&config.master_key)?;
    let db = Db::connect(&config.database_url, cipher).await?;
    db.migrate().await?;
    let store = Store::open(&config.blob_store, |name| std::env::var(name).ok())?;
    store.check().await?;

    let listener = TcpListener::bind(config.listen).await?;
    if !mcp::is_offered(&config) {
        tracing::info!("MCP is off: AZURE_FEDERATED_TOKEN_FILE is not set");
    }
    let version = config::version();
    tracing::info!(version, address = %config.listen, url = %config.public_url, "listening");
    let state = Arc::new(AppState {
        authenticator: Authenticator::new(&config.sign_in, sample)?,
        config,
        db,
        store,
        directory,
        uploads: Semaphore::new(UPLOADS_AT_ONCE),
    });
    let stop = CancellationToken::new();
    let worker = {
        let (state, stop) = (Arc::clone(&state), stop.clone());
        tokio::spawn(async move { worker::run(&state, stop).await })
    };
    let mut server = Box::pin(axum::serve(listener, app(state)).into_future());
    let farewell = tokio::select! {
        ended = &mut server => return Ok(ended?),
        farewell = told_to_stop() => farewell,
    };
    tracing::info!("stopping");
    stop.cancel();
    tokio::select! {
        ended = &mut server => ended?,
        () = tokio::time::sleep(farewell) => {}
    }
    worker.await?;
    Ok(())
}

/// For this long after a cluster's signal to stop, its load balancer may still send requests, and uploads go on.
const FAREWELL: Duration = Duration::from_secs(20);

/// Resolves on Ctrl-C and on the signal a cluster sends before it removes a pod. Returns for how long requests are
/// still to be answered.
async fn told_to_stop() -> Duration {
    let interrupted = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    let terminated = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = interrupted => Duration::ZERO,
        () = terminated => FAREWELL,
    }
}
