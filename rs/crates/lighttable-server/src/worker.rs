//! What happens without a request: deleting what has ended, and looking up whether people still have an account.

use std::time::Duration;

use lighttable_core::{Result, access::Recipient, directory::Directory};
use lighttable_db::Db;
use lighttable_store::Store;
use tokio_util::sync::CancellationToken;

use crate::AppState;

const PAUSE: Duration = Duration::from_secs(60);
const AT_ONCE: i64 = 500;
/// How often a person is looked up, and how many in one round.
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const PEOPLE_AT_ONCE: i64 = 50;

/// Works until the pod stops. Several pods may do it at once.
pub async fn run(state: &AppState, stop: CancellationToken) {
    let rounds = async {
        loop {
            if let Err(error) = sweep(&state.db, &state.store).await {
                tracing::error!(%error, "cleaning up failed; tried again soon");
            }
            if let Err(error) = check_people(&state.db, state.directory.as_ref()).await {
                tracing::error!(%error, "people were not checked; tried again soon");
            }
            tokio::time::sleep(PAUSE).await;
        }
    };
    // a round can end anywhere: another one finds what it left
    tokio::select! {
        () = rounds => {}
        () = stop.cancelled() => {}
    }
}

/// Deletes what has ended, until nothing is left that can be deleted now.
pub async fn sweep(db: &Db, store: &Store) -> Result<()> {
    loop {
        let objects = db.sweep(AT_ONCE).await?;
        let gone = store.delete(&objects).await;
        db.forget_objects(&gone).await?;
        if gone.is_empty() || gone.len() < objects.len() {
            return Ok(());
        }
    }
}

/// Notes the names and addresses people have now, and who has no account any more.
pub async fn check_people(db: &Db, directory: &dyn Directory) -> Result<()> {
    for id in db
        .claim_people_to_check(CHECK_EVERY, PEOPLE_AT_ONCE)
        .await?
    {
        match directory.person(&id).await {
            Ok(found) => {
                if found.is_none() {
                    let who = Recipient::Person(id.clone());
                    tracing::info!(id = who.id(), "a person has no account any more");
                }
                db.set_checked(&id, found.as_ref()).await?;
            }
            Err(error) => tracing::warn!(%error, "a person was not looked up"),
        }
    }
    Ok(())
}
