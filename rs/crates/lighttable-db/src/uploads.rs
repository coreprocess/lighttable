//! Filling a new version, file by file.

use lighttable_core::{
    Error, Result,
    access::Right,
    artifact::File,
    id::{Kind, new_id},
    path,
    terms::Limits,
};
use sqlx::{PgConnection, PgExecutor};

use crate::{
    Asking, Db,
    artifacts::{Locked, locked},
    commit, hash,
    links::{Link, replaced},
    versions::publish,
};

const COMPLETE: &str =
    "This upload is complete already. Ask for a new link to upload another version.";

pub(crate) fn file((path, size, sha256): (String, i64, String)) -> File {
    File {
        media_type: path::media_type(&path),
        size: size.unsigned_abs(),
        path,
        sha256,
    }
}

/// Names what a version holds, by the paths and checksums of its files in their order: other files, another digest.
pub fn digest_of(files: &[File]) -> String {
    let mut lines = String::new();
    for File { path, sha256, .. } in files {
        // no path has a line break
        lines.push_str(&format!("{path}\n{sha256}\n"));
    }
    hash(&lines)
}

/// What the uploader says the version holds; what is absent is not compared.
#[derive(Debug, Clone, Copy, Default)]
pub struct Expected<'a> {
    pub files: Option<u32>,
    pub bytes: Option<u64>,
    pub digest: Option<&'a str>,
}

/// How much a version holds: files and bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content {
    pub files: u32,
    pub bytes: u64,
}

/// An object that was just stored.
#[derive(Debug, Clone)]
pub struct Stored {
    pub blob_id: String,
    pub size: u64,
    pub sha256: String,
}

/// What became of an upload.
#[derive(Debug)]
pub struct Completed {
    pub title: String,
    pub number: u32,
    pub content: Content,
    /// False when it was complete before.
    pub is_new: bool,
}

/// The artifact and the state of the version the link fills: its number once it is complete, and what it is based on.
async fn draft_of(
    tx: &mut PgConnection,
    asking: Asking<'_>,
    link: &Link,
) -> Result<(Locked, Option<i32>, Option<i32>)> {
    let artifact = locked(tx, &link.artifact_id).await?;
    artifact.check(asking, Right::Edit)?;
    let version: Option<(Option<i32>, Option<i32>)> =
        sqlx::query_as("select number, based_on from versions where id = $1")
            .bind(&link.version_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(Error::internal)?;
    let (number, based_on) = version.ok_or_else(|| Error::not_found("The upload"))?;
    Ok((artifact, number, based_on))
}

/// What a version holds beside the file at `path`.
async fn beside(tx: &mut PgConnection, version_id: &str, path: &str) -> Result<Content> {
    let (files, bytes): (i64, i64) = sqlx::query_as(
        "select count(*), coalesce(sum(b.size), 0)::bigint from files f join blobs b on b.id = f.blob_id
         where f.version_id = $1 and f.path <> $2",
    )
    .bind(version_id)
    .bind(path)
    .fetch_one(tx)
    .await
    .map_err(Error::internal)?;
    Ok(Content {
        files: u32::try_from(files).map_err(Error::internal)?,
        bytes: bytes.unsigned_abs(),
    })
}

async fn files_of(executor: impl PgExecutor<'_>, version_id: &str) -> Result<Vec<File>> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "select f.path, b.size, b.sha256 from files f join blobs b on b.id = f.blob_id
         where f.version_id = $1 order by f.path collate \"C\"",
    )
    .bind(version_id)
    .fetch_all(executor)
    .await
    .map_err(Error::internal)?;
    Ok(rows.into_iter().map(file).collect())
}

/// Names like these cannot be unpacked together.
async fn check_name(tx: &mut PgConnection, version_id: &str, path: &str) -> Result<()> {
    let clash: Option<String> = sqlx::query_scalar(
        "select path from files where version_id = $1
         and (starts_with(path, $2 || '/') or starts_with($2, path || '/')) limit 1",
    )
    .bind(version_id)
    .bind(path)
    .fetch_optional(tx)
    .await
    .map_err(Error::internal)?;
    if let Some(clash) = clash {
        return Err(Error::invalid(format!(
            "'{path}' and '{clash}' cannot both be there: one would be a file and a folder at once."
        )));
    }
    Ok(())
}

/// Whether one more file fits. The message goes to the agent that asked for the upload.
fn check_room(beside: Content, size: u64, limits: &Limits) -> Result<()> {
    if beside.files >= limits.files {
        return Err(Error::TooLarge(format!(
            "An artifact holds at most {} files.",
            limits.files
        )));
    }
    if beside.bytes.saturating_add(size) > limits.artifact_bytes {
        return Err(Error::TooLarge(format!(
            "An artifact holds at most {} MB.",
            limits.artifact_bytes / 1_000_000
        )));
    }
    Ok(())
}

impl Db {
    /// Registers an object that is about to be stored. `size` is what the uploader announced.
    pub async fn begin_file(
        &self,
        asking: Asking<'_>,
        link: &Link,
        path: &str,
        size: u64,
        limits: &Limits,
    ) -> Result<String> {
        path::check(path)?;
        let mut tx = self.begin().await?;
        let (_, number, _) = draft_of(&mut tx, asking, link).await?;
        if number.is_some() {
            return Err(Error::conflict(COMPLETE));
        }
        check_room(beside(&mut tx, &link.version_id, path).await?, size, limits)?;
        check_name(&mut tx, &link.version_id, path).await?;
        let id = new_id(Kind::Blob);
        sqlx::query("insert into blobs (id, artifact_id, state) values ($1, $2, 'uploading')")
            .bind(&id)
            .bind(&link.artifact_id)
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
        commit(tx).await?;
        Ok(id)
    }

    /// Puts a stored object into the version, in place of the file that was there. If the artifact has the same
    /// content already, that object is used. An object that finds no place is left for `sweep`.
    pub async fn finish_file(
        &self,
        asking: Asking<'_>,
        link: &Link,
        path: &str,
        stored: &Stored,
        limits: &Limits,
    ) -> Result<File> {
        let size = i64::try_from(stored.size).map_err(Error::internal)?;
        let result = async {
            let mut tx = self.begin().await?;
            let (_, number, _) = draft_of(&mut tx, asking, link).await?;
            if number.is_some() {
                return Err(Error::conflict(COMPLETE));
            }
            check_room(
                beside(&mut tx, &link.version_id, path).await?,
                stored.size,
                limits,
            )?;
            // another file may have come in meanwhile
            check_name(&mut tx, &link.version_id, path).await?;
            let updated = sqlx::query(
                "update blobs set state = 'stored', size = $2, sha256 = $3, created_at = now()
                 where id = $1 and state = 'uploading'",
            )
            .bind(&stored.blob_id)
            .bind(size)
            .bind(&stored.sha256)
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
            if updated.rows_affected() == 0 {
                return Err(Error::Unavailable(
                    "The upload took too long. Send the file again.".to_owned(),
                ));
            }
            // the artifact's row is held, so the object that is found stays
            let same: Option<String> = sqlx::query_scalar(
                "select id from blobs
                 where artifact_id = $1 and state = 'stored' and sha256 = $2 and size = $3 and id <> $4 limit 1",
            )
            .bind(&link.artifact_id)
            .bind(&stored.sha256)
            .bind(size)
            .bind(&stored.blob_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(Error::internal)?;
            sqlx::query(
                "insert into files (version_id, path, blob_id) values ($1, $2, $3)
                 on conflict (version_id, path) do update set blob_id = excluded.blob_id",
            )
            .bind(&link.version_id)
            .bind(path)
            .bind(same.as_ref().unwrap_or(&stored.blob_id))
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
            commit(tx).await
        };
        if let Err(error) = result.await {
            self.abandon_file(&stored.blob_id).await?;
            return Err(error);
        }
        Ok(file((path.to_owned(), size, stored.sha256.clone())))
    }

    /// Nothing uses this object: it can go.
    pub async fn abandon_file(&self, blob_id: &str) -> Result<()> {
        sqlx::query("update blobs set state = 'deleting' where id = $1 and state = 'uploading'")
            .bind(blob_id)
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        Ok(())
    }

    pub async fn remove_file(&self, asking: Asking<'_>, link: &Link, path: &str) -> Result<()> {
        let mut tx = self.begin().await?;
        let (_, number, _) = draft_of(&mut tx, asking, link).await?;
        if number.is_some() {
            return Err(Error::conflict(COMPLETE));
        }
        sqlx::query("delete from files where version_id = $1 and path = $2")
            .bind(&link.version_id)
            .bind(path)
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
        commit(tx).await
    }

    /// The files of a version, complete or not, by their paths.
    pub async fn files_of_version(&self, version_id: &str) -> Result<Vec<File>> {
        files_of(&self.pool, version_id).await
    }

    /// A file of a version and the object that holds it.
    pub async fn stored_file(
        &self,
        version_id: &str,
        path: &str,
    ) -> Result<Option<(File, String)>> {
        let row: Option<(i64, String, String)> = sqlx::query_as(
            "select b.size, b.sha256, b.id from files f join blobs b on b.id = f.blob_id
             where f.version_id = $1 and f.path = $2",
        )
        .bind(version_id)
        .bind(path)
        .fetch_optional(&self.pool)
        .await
        .map_err(Error::internal)?;
        Ok(row.map(|(size, sha256, blob)| (file((path.to_owned(), size, sha256)), blob)))
    }

    /// Makes the uploaded files the current version, if it holds what the uploader says and nobody was faster.
    /// What is expected means all files of the version, also those it began with.
    /// Completing twice changes nothing.
    pub async fn complete(
        &self,
        asking: Asking<'_>,
        link: &Link,
        expected: Expected<'_>,
    ) -> Result<Completed> {
        let mut tx = self.begin().await?;
        let (artifact, number, based_on) = draft_of(&mut tx, asking, link).await?;
        // no file has an empty path
        let content = beside(&mut tx, &link.version_id, "").await?;
        let title = artifact.row.title.clone();
        if let Some(number) = number {
            return Ok(Completed {
                title,
                number: number.unsigned_abs(),
                content,
                is_new: false,
            });
        }
        let is_expected = expected.files.is_none_or(|files| files == content.files)
            && expected.bytes.is_none_or(|bytes| bytes == content.bytes);
        if !is_expected || content.files == 0 {
            return Err(Error::conflict(format!(
                "The new version holds {} files with {} bytes, not what you say. The manifest of the link lists them. \
                 Upload what is missing, then complete again.",
                content.files, content.bytes
            )));
        }
        if let Some(expected) = expected.digest {
            let files = files_of(&mut *tx, &link.version_id).await?;
            let held = digest_of(&files);
            if held != expected {
                return Err(Error::conflict(
                    "The new version holds other files than you say: something else uses the link, too. Compare them \
                     with the manifest of the link, or start again with a new link.",
                ));
            }
        }
        if based_on != artifact.row.current_number {
            return Err(replaced(&mut tx, &link.artifact_id, artifact.row.current_number).await);
        }
        let number = publish(&mut tx, &artifact, &link.version_id).await?;
        commit(tx).await?;
        Ok(Completed {
            title,
            number: number.unsigned_abs(),
            content,
            is_new: true,
        })
    }
}
