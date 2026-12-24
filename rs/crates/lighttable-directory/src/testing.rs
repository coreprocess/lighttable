//! Helpers of the unit tests.

use std::path::PathBuf;

use axum::Router;
use url::Url;

/// Serves the routes on a port of this machine until the test ends.
pub async fn serve(router: Router) -> Url {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a free port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(async move { axum::serve(listener, router).await });
    Url::parse(&format!("http://{address}")).expect("an address")
}

pub fn temporary_file(name: &str, content: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("lighttable-{}-{name}", std::process::id()));
    std::fs::write(&path, content).expect("a writable directory");
    path
}
