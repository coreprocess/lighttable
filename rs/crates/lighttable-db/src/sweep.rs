//! Cleaning up: what has reached its end is deleted, not hidden.

use std::time::Duration;

use lighttable_core::{Error, Result, Timestamp, terms::DRAFT_LIFETIME};
use time::OffsetDateTime;

use crate::{Db, artifacts::bury, commit};

/// An upload takes no longer than this; an object that is not stored by then was given up.
pub const UPLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const GIVEN_UP: Duration = Duration::from_secs(3 * 60 * 60);
/// How long an address says that the artifact has ended.
const TOMBSTONE_LIFETIME: Duration = Duration::from_secs(365 * 24 * 60 * 60);
/// Names the advisory lock: one pod sweeps at a time.
const LOCK: i64 = 0x6c69_6768_7401;

fn before(age: Duration) -> OffsetDateTime {
    (Timestamp::now() - age).into()
}

impl Db {
    /// Deletes what has ended from the database and returns the objects nothing refers to any more. They are given
    /// again until `forget_objects` hears that they are gone. Nothing while another pod is at it.
    pub async fn sweep(&self, limit: i64) -> Result<Vec<String>> {
        let mut guard = self.begin().await?;
        let is_free: bool = sqlx::query_scalar("select pg_try_advisory_xact_lock($1)")
            .bind(LOCK)
            .fetch_one(&mut *guard)
            .await
            .map_err(Error::internal)?;
        if !is_free {
            return Ok(Vec::new());
        }
        self.end_artifacts(limit).await?;
        self.end_versions().await?;
        for (query, end) in [
            (
                "delete from links where expires_at < $1",
                before(Duration::ZERO),
            ),
            (
                "delete from mcp_sign_ins where expires_at < $1",
                before(Duration::ZERO),
            ),
            (
                "delete from tombstones where ended_at < $1",
                before(TOMBSTONE_LIFETIME),
            ),
            (
                "update blobs set state = 'deleting' where state = 'uploading' and created_at < $1",
                before(GIVEN_UP),
            ),
        ] {
            sqlx::query(query)
                .bind(end)
                .execute(&self.pool)
                .await
                .map_err(Error::internal)?;
        }
        self.unlink_objects(limit).await?;
        // in any order, so that objects the store does not delete keep nobody waiting
        sqlx::query_scalar(
            "select id from blobs where state = 'deleting' order by random() limit $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)
    }

    /// The objects are gone from the store.
    pub async fn forget_objects(&self, ids: &[String]) -> Result<()> {
        sqlx::query("delete from blobs where id = any($1) and state = 'deleting'")
            .bind(ids)
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        Ok(())
    }

    async fn end_artifacts(&self, limit: i64) -> Result<()> {
        let mut tx = self.begin().await?;
        let expired: Vec<String> = sqlx::query_scalar(
            "select id from artifacts where expires_at <= now() order by expires_at limit $1 for update skip locked",
        )
        .bind(limit)
        .fetch_all(&mut *tx)
        .await
        .map_err(Error::internal)?;
        for id in &expired {
            bury(&mut tx, id, true).await?;
        }
        commit(tx).await?;
        if !expired.is_empty() {
            tracing::info!(artifacts = ?expired, "expired");
        }
        Ok(())
    }

    /// Old versions, uploads nobody completed, and artifacts that never got a file.
    async fn end_versions(&self) -> Result<()> {
        sqlx::query("delete from versions where ends_at <= now()")
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        sqlx::query("delete from versions where number is null and created_at < $1")
            .bind(before(DRAFT_LIFETIME))
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        // with the rows held, so that nobody begins an upload between looking and deleting
        let mut tx = self.begin().await?;
        let empty: Vec<String> = sqlx::query_scalar(
            "select id from artifacts where current_number is null and created_at < $1 for update skip locked",
        )
        .bind(before(DRAFT_LIFETIME))
        .fetch_all(&mut *tx)
        .await
        .map_err(Error::internal)?;
        sqlx::query(
            "delete from artifacts a where id = any($1)
             and not exists (select from versions v where v.artifact_id = a.id)",
        )
        .bind(empty)
        .execute(&mut *tx)
        .await
        .map_err(Error::internal)?;
        commit(tx).await
    }

    /// Marks stored objects no file refers to. New references are made only while the artifact's row is held, so its
    /// lock decides who comes first.
    async fn unlink_objects(&self, limit: i64) -> Result<()> {
        let artifacts: Vec<String> = sqlx::query_scalar(
            "select distinct artifact_id from blobs b
             where state = 'stored' and not exists (select from files f where f.blob_id = b.id) limit $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)?;
        for id in artifacts {
            let mut tx = self.begin().await?;
            sqlx::query("select from artifacts where id = $1 for update")
                .bind(&id)
                .execute(&mut *tx)
                .await
                .map_err(Error::internal)?;
            sqlx::query(
                "update blobs b set state = 'deleting' where artifact_id = $1 and state = 'stored'
                 and not exists (select from files f where f.blob_id = b.id)",
            )
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
            commit(tx).await?;
        }
        Ok(())
    }
}
