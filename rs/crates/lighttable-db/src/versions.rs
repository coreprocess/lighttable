//! The versions of an artifact.

use lighttable_core::{
    Error, Result, Timestamp,
    access::{Holder, Right},
    artifact::{Author, Version},
    id::{Kind, new_id},
};
use sqlx::{FromRow, PgConnection};
use time::OffsetDateTime;

use crate::{
    Asking, Db,
    artifacts::{Locked, locked},
    commit, known,
    links::replaced,
};

#[derive(FromRow)]
pub(crate) struct VersionRow {
    pub artifact_id: String,
    pub number: Option<i32>,
    pub author_kind: String,
    pub author_id: String,
    pub author_name: String,
    pub created_at: OffsetDateTime,
    pub ends_at: Option<OffsetDateTime>,
    pub files: i32,
    pub bytes: i64,
    pub start_path: Option<String>,
}

impl VersionRow {
    pub fn into_version(self) -> Result<Version> {
        Ok(Version {
            number: known(self.number)?.unsigned_abs(),
            by: Author {
                holder: known(Holder::from_parts(&self.author_kind, &self.author_id))?,
                name: self.author_name,
            },
            created_at: self.created_at.into(),
            files: self.files.unsigned_abs(),
            bytes: self.bytes.unsigned_abs(),
            start_path: self.start_path,
            deleted_at: self.ends_at.map(Timestamp::from),
        })
    }
}

/// How a version comes into being: by whom, and what it was made from.
pub(crate) async fn draft(
    tx: &mut PgConnection,
    asking: Asking<'_>,
    artifact_id: &str,
    based_on: Option<i32>,
    keeps_files: bool,
) -> Result<String> {
    let id = new_id(Kind::Version);
    let holder = &asking.actor.holder;
    sqlx::query(
        "insert into versions (id, artifact_id, based_on, keeps_files, author_kind, author_id, author_name)
         values ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(&id)
    .bind(artifact_id)
    .bind(based_on)
    .bind(keeps_files)
    .bind(holder.kind())
    .bind(holder.id())
    .bind(&asking.actor.name)
    .execute(tx)
    .await
    .map_err(Error::internal)?;
    Ok(id)
}

/// Lets a version start with the files of another one. The artifact's row is held, so none of them is being deleted.
pub(crate) async fn copy_files(
    tx: &mut PgConnection,
    artifact_id: &str,
    number: i32,
    to: &str,
) -> Result<()> {
    let copied = sqlx::query(
        "insert into files (version_id, path, blob_id)
         select $3, f.path, f.blob_id from files f join versions v on v.id = f.version_id
         where v.artifact_id = $1 and v.number = $2",
    )
    .bind(artifact_id)
    .bind(number)
    .bind(to)
    .execute(tx)
    .await
    .map_err(Error::internal)?;
    if copied.rows_affected() == 0 {
        return Err(Error::not_found(format!("Version {number}")));
    }
    Ok(())
}

/// Makes a draft the current version; its files are complete. Returns its number.
pub(crate) async fn publish(
    tx: &mut PgConnection,
    artifact: &Locked,
    version_id: &str,
) -> Result<i32> {
    let paths: Vec<(String, i64)> = sqlx::query_as(
        "select f.path, b.size from files f join blobs b on b.id = f.blob_id where f.version_id = $1",
    )
    .bind(version_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(Error::internal)?;
    let bytes: i64 = paths.iter().map(|(_, size)| size).sum();
    let start = lighttable_core::path::start_of(paths.iter().map(|(path, _)| path.as_str()));
    let id = &artifact.row.id;
    let number = artifact.row.last_number + 1;
    let end = Timestamp::now() + artifact.terms.version_lifetime();
    sqlx::query("update versions set ends_at = $3 where artifact_id = $1 and number = $2")
        .bind(id)
        .bind(artifact.row.current_number)
        .bind(OffsetDateTime::from(end))
        .execute(&mut *tx)
        .await
        .map_err(Error::internal)?;
    sqlx::query(
        "update versions set number = $2, created_at = now(), files = $3, bytes = $4, start_path = $5 where id = $1",
    )
    .bind(version_id)
    .bind(number)
    .bind(i32::try_from(paths.len()).map_err(Error::internal)?)
    .bind(bytes)
    .bind(start)
    .execute(&mut *tx)
    .await
    .map_err(Error::internal)?;
    sqlx::query(
        "update artifacts set current_number = $2, last_number = $2, changed_at = now(), expires_at = $3 where id = $1",
    )
    .bind(id)
    .bind(number)
    .bind(artifact.renewed_end(artifact.facts.is_open_to_people()))
    .execute(tx)
    .await
    .map_err(Error::internal)?;
    Ok(number)
}

fn row_number(number: u32) -> Result<i32> {
    i32::try_from(number).map_err(|_| Error::not_found(format!("Version {number}")))
}

impl Db {
    /// All versions, the newest first.
    pub async fn versions(&self, artifact_id: &str) -> Result<Vec<Version>> {
        let rows: Vec<VersionRow> = sqlx::query_as(
            "select v.artifact_id, v.number, v.author_kind, v.author_id, v.author_name, v.created_at, v.files, v.bytes,
                 v.start_path, case when v.ends_at is not null then least(v.ends_at, a.expires_at) end as ends_at
             from versions v join artifacts a on a.id = v.artifact_id
             where v.artifact_id = $1 and v.number is not null order by v.number desc",
        )
        .bind(artifact_id)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)?;
        rows.into_iter().map(VersionRow::into_version).collect()
    }

    /// What files and links refer to.
    pub async fn version_id(&self, artifact_id: &str, number: u32) -> Result<Option<String>> {
        sqlx::query_scalar("select id from versions where artifact_id = $1 and number = $2")
            .bind(artifact_id)
            .bind(row_number(number)?)
            .fetch_optional(&self.pool)
            .await
            .map_err(Error::internal)
    }

    /// Makes an old version the current one again, as a new version, if `based_on` is still the current one. Returns
    /// its number.
    pub async fn restore(
        &self,
        asking: Asking<'_>,
        id: &str,
        number: u32,
        based_on: u32,
    ) -> Result<u32> {
        let number = row_number(number)?;
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        artifact.check(asking, Right::Edit)?;
        let current = artifact.row.current_number;
        if current != Some(row_number(based_on)?) {
            return Err(replaced(&mut tx, id, current).await);
        }
        if current == Some(number) {
            return Err(Error::conflict("This is the current version already."));
        }
        let version = draft(&mut tx, asking, id, current, false).await?;
        copy_files(&mut tx, id, number, &version).await?;
        let new = publish(&mut tx, &artifact, &version).await?;
        commit(tx).await?;
        Ok(new.unsigned_abs())
    }

    /// Deletes an old version. The current one goes only with the artifact.
    pub async fn delete_version(&self, asking: Asking<'_>, id: &str, number: u32) -> Result<()> {
        let number = row_number(number)?;
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        artifact.check(asking, Right::Edit)?;
        if artifact.row.current_number == Some(number) {
            return Err(Error::conflict(
                "The current version cannot be deleted. Restore another one first, or delete the artifact.",
            ));
        }
        let deleted = sqlx::query("delete from versions where artifact_id = $1 and number = $2")
            .bind(id)
            .bind(number)
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
        if deleted.rows_affected() == 0 {
            return Err(Error::not_found(format!("Version {number}")));
        }
        commit(tx).await
    }
}
