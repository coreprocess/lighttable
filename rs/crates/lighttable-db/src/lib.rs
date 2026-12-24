//! PostgreSQL access of Lighttable. Queries are checked at run time; the schema is in `db/migrations`.
//!
//! Whatever changes an artifact locks its row first (`artifacts::locked`), so that rights, versions and files are
//! checked and changed in one piece, on however many pods.

pub mod admin;
pub mod artifacts;
pub mod cipher;
pub mod crews;
pub mod grants;
pub mod links;
pub mod mcp_sign_ins;
pub mod principals;
pub mod settings;
pub mod sweep;
#[cfg(feature = "testing")]
pub mod testing;
pub mod uploads;
pub mod versions;

use std::time::Duration;

use lighttable_core::{
    Error, Result,
    access::{Actor, Members, Right},
};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};

pub use cipher::Cipher;

static MIGRATIONS: Migrator = sqlx::migrate!("../../../db/migrations");

/// The database, shared by all parts of one pod.
#[derive(Clone)]
pub struct Db {
    pool: PgPool,
    cipher: Cipher,
}

/// Who wants something, and what the directory said about the people who matter for it.
#[derive(Clone, Copy)]
pub struct Asking<'a> {
    pub actor: &'a Actor,
    pub members: &'a Members,
}

impl Db {
    pub async fn connect(url: &str, cipher: Cipher) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(20)
            .acquire_timeout(Duration::from_secs(10))
            .connect(url)
            .await
            .map_err(Error::internal)?;
        Ok(Self { pool, cipher })
    }

    /// Brings the schema up to date; several pods may call it at once.
    pub async fn migrate(&self) -> Result<()> {
        MIGRATIONS.run(&self.pool).await.map_err(Error::internal)
    }

    /// Fails when the database does not answer.
    pub async fn ping(&self) -> Result<()> {
        sqlx::query("select 1")
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        Ok(())
    }

    pub const fn cipher(&self) -> &Cipher {
        &self.cipher
    }

    async fn begin(&self) -> Result<sqlx::PgTransaction<'static>> {
        self.pool.begin().await.map_err(Error::internal)
    }

    /// For what is put together from several queries: all of them see the same state.
    async fn snapshot(&self) -> Result<sqlx::PgTransaction<'static>> {
        self.pool
            .begin_with("begin isolation level repeatable read read only")
            .await
            .map_err(Error::internal)
    }
}

async fn commit(tx: sqlx::PgTransaction<'_>) -> Result<()> {
    tx.commit().await.map_err(Error::internal)
}

/// SHA-256 in hexadecimal digits: how secrets are kept.
fn hash(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What a column holds that a check constraint limits.
fn known<T>(value: Option<T>) -> Result<T> {
    value.ok_or_else(|| Error::internal("the database holds a value of an unknown kind"))
}

fn needed(right: Right) -> Error {
    Error::forbidden(match right {
        Right::Read => "You have no access to this artifact.",
        Right::Edit => "You may only read this artifact, not change it.",
    })
}
