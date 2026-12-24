//! How long things stay.

use lighttable_core::{Error, Result, terms::Terms};
use sqlx::PgExecutor;

use crate::Db;

pub(crate) async fn terms(executor: impl PgExecutor<'_>) -> Result<Terms> {
    let (private, shared, version): (i32, i32, i32) =
        sqlx::query_as("select private_hours, shared_days, version_days from settings")
            .fetch_one(executor)
            .await
            .map_err(Error::internal)?;
    Ok(Terms {
        private_hours: private.unsigned_abs(),
        shared_days: shared.unsigned_abs(),
        version_days: version.unsigned_abs(),
    })
}

impl Db {
    pub async fn terms(&self) -> Result<Terms> {
        terms(&self.pool).await
    }

    /// Counts for what is created, shared, replaced or extended from now on; ends that are set stay, also those of old versions.
    pub async fn set_terms(&self, terms: &Terms) -> Result<()> {
        terms.check()?;
        let number = |value: u32| i32::try_from(value).map_err(Error::internal);
        sqlx::query("update settings set private_hours = $1, shared_days = $2, version_days = $3")
            .bind(number(terms.private_hours)?)
            .bind(number(terms.shared_days)?)
            .bind(number(terms.version_days)?)
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        Ok(())
    }
}
