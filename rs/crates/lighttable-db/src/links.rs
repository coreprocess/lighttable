//! Links for programs. What a link opens is decided when it is used: by the right its issuer has then.

use lighttable_core::{
    Error, Result, Timestamp,
    access::{Actor, Holder, Right},
    id::{SECRET_CHARS, random_token},
    terms::LINK_LIFETIME,
};
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::{
    Asking, Db,
    artifacts::{Locked, locked},
    commit, hash, known,
    versions::{copy_files, draft},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Read,
    Upload,
}

impl Direction {
    const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Upload => "upload",
        }
    }
}

/// A new link. It has no `Debug`, so that the token cannot end up in a log.
pub struct NewLink {
    pub token: String,
    pub expires_at: Timestamp,
    /// The version it reads, or the one an upload is based on.
    pub version: Option<u32>,
}

/// What a link stands for.
#[derive(Debug, Clone)]
pub struct Link {
    pub artifact_id: String,
    pub version_id: String,
    /// Absent while the version is uploaded.
    pub number: Option<u32>,
    /// Whether the version began with the files of the one before.
    pub keeps_files: bool,
    pub direction: Direction,
    /// What its issuer has to have when it is used.
    pub needed: Right,
    pub issuer: Actor,
    pub expires_at: Timestamp,
}

async fn insert(
    tx: &mut PgConnection,
    asking: Asking<'_>,
    artifact: &Locked,
    version_id: &str,
    direction: Direction,
    needed: Right,
    version_end: Option<OffsetDateTime>,
) -> Result<(String, Timestamp)> {
    let token = random_token(SECRET_CHARS);
    let mut expires_at = (Timestamp::now() + LINK_LIFETIME).min(artifact.row.expires_at.into());
    if let Some(end) = version_end {
        expires_at = expires_at.min(end.into());
    }
    let issuer = &asking.actor.holder;
    sqlx::query(
        "insert into links (hash, artifact_id, version_id, direction, needed, issuer_kind, issuer_id, issuer_name,
             expires_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(hash(&token))
    .bind(&artifact.row.id)
    .bind(version_id)
    .bind(direction.name())
    .bind(needed.name())
    .bind(issuer.kind())
    .bind(issuer.id())
    .bind(&asking.actor.name)
    .bind(OffsetDateTime::from(expires_at))
    .execute(tx)
    .await
    .map_err(Error::internal)?;
    Ok((token, expires_at))
}

impl Db {
    /// A link that reads one version; the current one when none is named. Old versions are for editors.
    pub async fn read_link(
        &self,
        asking: Asking<'_>,
        id: &str,
        number: Option<u32>,
    ) -> Result<NewLink> {
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        let current = artifact.row.current_number.map(i32::unsigned_abs);
        let Some(number) = number.or(current) else {
            return Err(Error::conflict(
                "Nothing was uploaded to this artifact yet.",
            ));
        };
        let needed = if Some(number) == current {
            Right::Read
        } else {
            Right::Edit
        };
        artifact.check(asking, needed)?;
        let version: Option<(String, Option<OffsetDateTime>)> = sqlx::query_as(
            "select id, ends_at from versions
             where artifact_id = $1 and number = $2 and (ends_at is null or ends_at > now())",
        )
        .bind(id)
        .bind(i64::from(number))
        .fetch_optional(&mut *tx)
        .await
        .map_err(Error::internal)?;
        let (version, version_end) =
            version.ok_or_else(|| Error::not_found(format!("Version {number}")))?;
        let (token, expires_at) = insert(
            &mut tx,
            asking,
            &artifact,
            &version,
            Direction::Read,
            needed,
            version_end,
        )
        .await?;
        commit(tx).await?;
        Ok(NewLink {
            token,
            expires_at,
            version: Some(number),
        })
    }

    /// A link that fills one new version. `based_on` is the version the uploader knows; without it, nothing that is
    /// there is replaced. With `keep_files` the new version starts with its files.
    pub async fn upload_link(
        &self,
        asking: Asking<'_>,
        id: &str,
        based_on: Option<u32>,
        keep_files: bool,
    ) -> Result<NewLink> {
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        artifact.check(asking, Right::Edit)?;
        let current = artifact.row.current_number;
        match (based_on, current) {
            (None, Some(current)) => {
                return Err(Error::invalid(format!(
                    "Say which version you worked from (based_on), so that nobody's work is lost. The current one is \
                     {current}."
                )));
            }
            (Some(known), current) if current.map(i32::unsigned_abs) != Some(known) => {
                return Err(replaced(&mut tx, id, current).await);
            }
            _ => {}
        }
        let kept = current.filter(|_| keep_files);
        let version = draft(&mut tx, asking, id, current, kept.is_some()).await?;
        if let Some(kept) = kept {
            copy_files(&mut tx, id, kept, &version).await?;
        }
        let (direction, needed) = (Direction::Upload, Right::Edit);
        let (token, expires_at) = insert(
            &mut tx, asking, &artifact, &version, direction, needed, None,
        )
        .await?;
        commit(tx).await?;
        Ok(NewLink {
            token,
            expires_at,
            version: current.map(i32::unsigned_abs),
        })
    }

    pub async fn link(&self, token: &str) -> Result<Option<Link>> {
        type Row = (
            String,
            String,
            Option<i32>,
            bool,
            String,
            String,
            String,
            String,
            String,
            OffsetDateTime,
        );
        let row: Option<Row> = sqlx::query_as(
            "select l.artifact_id, l.version_id, v.number, v.keeps_files, l.direction, l.needed, l.issuer_kind,
                 l.issuer_id, l.issuer_name, l.expires_at
             from links l join versions v on v.id = l.version_id join artifacts a on a.id = l.artifact_id
             where l.hash = $1 and l.expires_at > now() and a.expires_at > now()",
        )
        .bind(hash(token))
        .fetch_optional(&self.pool)
        .await
        .map_err(Error::internal)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let (
            artifact_id,
            version_id,
            number,
            keeps_files,
            direction,
            needed,
            kind,
            issuer,
            name,
            expires_at,
        ) = row;
        let directions = [Direction::Read, Direction::Upload];
        let direction = directions.into_iter().find(|it| it.name() == direction);
        Ok(Some(Link {
            artifact_id,
            version_id,
            number: number.map(i32::unsigned_abs),
            keeps_files,
            direction: known(direction)?,
            needed: known(Right::from_name(&needed))?,
            issuer: Actor {
                holder: known(Holder::from_parts(&kind, &issuer))?,
                name,
                started_by: None,
            },
            expires_at: expires_at.into(),
        }))
    }
}

/// Somebody was faster.
pub(crate) async fn replaced(tx: &mut PgConnection, id: &str, current: Option<i32>) -> Error {
    let author: std::result::Result<Option<String>, _> = sqlx::query_scalar(
        "select author_name from versions where artifact_id = $1 and number = $2",
    )
    .bind(id)
    .bind(current)
    .fetch_optional(tx)
    .await;
    match (author, current) {
        (Ok(Some(author)), Some(number)) => Error::conflict(format!(
            "The artifact was replaced meanwhile: version {number} by {author} is the current one. Look at it before \
             you replace it."
        )),
        (Err(error), _) => Error::internal(error),
        _ => Error::conflict("The artifact has no such version."),
    }
}
