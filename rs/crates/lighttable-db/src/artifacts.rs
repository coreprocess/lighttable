//! Artifacts: creating, finding, naming, extending and deleting them.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    str::FromStr,
    time::Duration,
};

use lighttable_core::{
    Error, Result, Timestamp,
    access::{Actor, Facts, Grant, Holder, Pass, Recipient, Right},
    artifact::{Artifact, Author, File, Version},
    id::{Kind, new_id},
    terms::Terms,
    text,
};
use sqlx::{FromRow, PgConnection, PgExecutor};
use time::OffsetDateTime;

use crate::{Asking, Db, commit, known, needed, principals, settings, versions::VersionRow};

#[derive(FromRow)]
pub(crate) struct ArtifactRow {
    pub id: String,
    pub title: String,
    pub created_at: OffsetDateTime,
    pub changed_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub keep_hours: Option<i32>,
    pub creator_kind: String,
    pub creator_id: String,
    pub creator_name: String,
    pub owner_id: Option<String>,
    pub current_number: Option<i32>,
    pub last_number: i32,
}

/// What is to be created.
pub struct New<'a> {
    pub title: &'a str,
    /// The longest term when absent.
    pub keep_hours: Option<u32>,
    /// Repeating a request with the same key finds what the first one created.
    pub key: Option<&'a str>,
}

/// Which artifacts of a person are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Their own.
    Mine,
    /// Those of others: shared with them, with a group of theirs or with the whole organisation.
    Shared,
    /// Everything they can open.
    All,
}

pub struct Query<'a> {
    /// Part of the title.
    pub text: &'a str,
    /// Goes on after this place.
    pub after: Option<Cursor>,
    pub limit: u32,
}

/// A place in a list that begins with what changed last. It stays where it is when the artifact there is changed or
/// deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub changed_at: Timestamp,
    pub id: String,
}

impl fmt::Display for Cursor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{},{}", self.changed_at, self.id)
    }
}

impl FromStr for Cursor {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let place = text.split_once(',').and_then(|(changed_at, id)| {
            Some(Self {
                changed_at: Timestamp::parse(changed_at)?,
                id: id.to_owned(),
            })
        });
        place.ok_or_else(|| Error::invalid("after: the value of 'next' in the page before"))
    }
}

impl Query<'_> {
    /// The two values a query compares with; nothing on the first page.
    pub(crate) fn place(&self) -> (Option<OffsetDateTime>, Option<&str>) {
        let place = self.after.as_ref();
        (
            place.map(|place| place.changed_at.into()),
            place.map(|place| place.id.as_str()),
        )
    }
}

/// An artifact whose row the transaction holds.
pub(crate) struct Locked {
    pub row: ArtifactRow,
    pub facts: Facts,
    pub terms: Terms,
}

impl Locked {
    pub fn check(&self, asking: Asking<'_>, right: Right) -> Result<()> {
        let has = self.facts.right_of(&asking.actor.holder, asking.members);
        match has {
            Some(has) if has >= right => Ok(()),
            Some(_) => Err(needed(Right::Edit)),
            None => Err(needed(Right::Read)),
        }
    }

    /// When it ends if its term starts now; never earlier than before.
    pub fn renewed_end(&self, is_open_to_people: bool) -> OffsetDateTime {
        let hours = self.row.keep_hours.map(i32::unsigned_abs);
        let end = self.terms.end(Timestamp::now(), is_open_to_people, hours);
        self.row.expires_at.max(end.into())
    }
}

/// Locks an artifact and reads what decides about it.
pub(crate) async fn locked(tx: &mut PgConnection, id: &str) -> Result<Locked> {
    let row: Option<ArtifactRow> =
        sqlx::query_as("select * from artifacts where id = $1 and expires_at > now() for update")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(Error::internal)?;
    let Some(row) = row else {
        return Err(missing(tx, id).await);
    };
    let mut facts = facts_of(tx, &[id.to_owned()]).await?;
    Ok(Locked {
        facts: facts.remove(id).unwrap_or_default(),
        terms: settings::terms(&mut *tx).await?,
        row,
    })
}

/// Why there is no such artifact.
async fn missing(tx: &mut PgConnection, id: &str) -> Error {
    let ended: std::result::Result<Option<(OffsetDateTime, bool)>, _> = sqlx::query_as(
        "select ended_at, is_expired from tombstones where artifact_id = $1
         union all select expires_at, true from artifacts where id = $1 limit 1",
    )
    .bind(id)
    .fetch_optional(tx)
    .await;
    match ended {
        Ok(Some((ended_at, is_expired))) => Error::Ended {
            ended_at: ended_at.into(),
            is_expired,
        },
        Ok(None) => Error::not_found("The artifact"),
        Err(error) => Error::internal(error),
    }
}

/// Grants and passes of the artifacts, with the names of everyone in them.
pub(crate) async fn facts_of(
    connection: &mut PgConnection,
    ids: &[String],
) -> Result<HashMap<String, Facts>> {
    #[derive(FromRow)]
    struct GrantRow {
        artifact_id: String,
        kind: String,
        recipient_id: String,
        access: String,
        name: Option<String>,
        mail: Option<String>,
        is_gone: bool,
    }
    #[derive(FromRow)]
    struct PassRow {
        artifact_id: String,
        crew_id: String,
        crew_name: Option<String>,
        from_kind: String,
        from_id: String,
        from_name: Option<String>,
        access: String,
        is_gone: bool,
    }
    let grants: Vec<GrantRow> = sqlx::query_as(
        "select g.artifact_id, g.kind, g.recipient_id, g.access, p.name, p.mail, p.gone_since is not null as is_gone
         from grants g left join principals p on p.kind = g.kind and p.id = g.recipient_id
         where g.artifact_id = any($1)
         order by array_position(array['person', 'group', 'organisation', 'crew'], g.kind), p.name, g.recipient_id",
    )
    .bind(ids)
    .fetch_all(&mut *connection)
    .await
    .map_err(Error::internal)?;
    let passes: Vec<PassRow> = sqlx::query_as(
        "select s.artifact_id, s.crew_id, c.name as crew_name, s.from_kind, s.from_id, f.name as from_name, s.access,
             f.gone_since is not null as is_gone
         from passes s
         left join principals c on c.kind = 'crew' and c.id = s.crew_id
         left join principals f on f.kind = s.from_kind and f.id = s.from_id
         where s.artifact_id = any($1) order by c.name, s.crew_id, f.name, s.from_id",
    )
    .bind(ids)
    .fetch_all(connection)
    .await
    .map_err(Error::internal)?;
    let mut facts: HashMap<String, Facts> = HashMap::new();
    for row in grants {
        let theirs = facts.entry(row.artifact_id).or_default();
        if row.is_gone {
            theirs.gone.insert(row.recipient_id.clone());
        }
        let grant = Grant {
            to: known(Recipient::from_parts(&row.kind, &row.recipient_id))?,
            name: row.name.unwrap_or_default(),
            mail: row.mail,
            right: known(Right::from_name(&row.access))?,
        };
        theirs.grants.push(grant);
    }
    for row in passes {
        let theirs = facts.entry(row.artifact_id).or_default();
        if row.is_gone {
            theirs.gone.insert(row.from_id.clone());
        }
        let pass = Pass {
            crew_id: row.crew_id,
            crew_name: row.crew_name.unwrap_or_default(),
            from: known(Holder::from_parts(&row.from_kind, &row.from_id))?,
            from_name: row.from_name.unwrap_or_default(),
            right: known(Right::from_name(&row.access))?,
        };
        theirs.passes.push(pass);
    }
    Ok(facts)
}

/// Completes rows of artifacts, in their order.
async fn assembled(connection: &mut PgConnection, rows: Vec<ArtifactRow>) -> Result<Vec<Artifact>> {
    let ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    let mut facts = facts_of(connection, &ids).await?;
    let versions: Vec<VersionRow> = sqlx::query_as(
        "select v.* from versions v join artifacts a on a.id = v.artifact_id and a.current_number = v.number
         where a.id = any($1)",
    )
    .bind(&ids)
    .fetch_all(connection)
    .await
    .map_err(Error::internal)?;
    let versions: Result<HashMap<String, Version>> = versions
        .into_iter()
        .map(|row| Ok((row.artifact_id.clone(), row.into_version()?)))
        .collect();
    let mut versions = versions?;
    rows.into_iter()
        .map(|row| {
            Ok(Artifact {
                facts: facts.remove(&row.id).unwrap_or_default(),
                current: versions.remove(&row.id),
                creator: Author {
                    holder: known(Holder::from_parts(&row.creator_kind, &row.creator_id))?,
                    name: row.creator_name,
                },
                id: row.id,
                title: row.title,
                created_at: row.created_at.into(),
                changed_at: row.changed_at.into(),
                expires_at: row.expires_at.into(),
                owner_id: row.owner_id,
            })
        })
        .collect()
}

pub(crate) async fn set_grant(
    executor: impl PgExecutor<'_>,
    artifact_id: &str,
    to: &Recipient,
    right: Right,
) -> Result<()> {
    sqlx::query(
        "insert into grants (artifact_id, kind, recipient_id, access) values ($1, $2, $3, $4)
         on conflict (artifact_id, kind, recipient_id) do update set access = excluded.access",
    )
    .bind(artifact_id)
    .bind(to.kind())
    .bind(to.id())
    .bind(right.name())
    .execute(executor)
    .await
    .map_err(Error::internal)?;
    Ok(())
}

/// Deletes an artifact whose row the transaction holds; `sweep` removes what lies in the store.
pub(crate) async fn bury(tx: &mut PgConnection, id: &str, is_expired: bool) -> Result<()> {
    sqlx::query("update blobs set state = 'deleting' where artifact_id = $1 and state = 'stored'")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(Error::internal)?;
    sqlx::query(
        "with gone as (delete from artifacts where id = $1 returning id, expires_at)
         insert into tombstones (artifact_id, ended_at, is_expired)
         select id, case when $2 then expires_at else now() end, $2 from gone",
    )
    .bind(id)
    .bind(is_expired)
    .execute(tx)
    .await
    .map_err(Error::internal)?;
    Ok(())
}

impl Db {
    /// A new artifact without files. A person can open and edit what they create, a crew keeps it to itself.
    pub async fn create_artifact(&self, actor: &Actor, new: New<'_>) -> Result<String> {
        let title = text::title(new.title)?;
        let holder = &actor.holder;
        let (is_person, owner) = match holder {
            Holder::Person(id) => (true, Some(id)),
            Holder::Crew(_) => (false, None),
        };
        if new.keep_hours == Some(0) {
            return Err(Error::invalid("An artifact stays at least one hour."));
        }
        let mut tx = self.begin().await?;
        let terms = settings::terms(&mut *tx).await?;
        let end: OffsetDateTime = terms
            .end(Timestamp::now(), is_person, new.keep_hours)
            .into();
        // more than the longest term is kept as such: it can be longer once people can open the artifact
        let keep_hours = new.keep_hours.and_then(|hours| i32::try_from(hours).ok());
        let id: Option<String> = sqlx::query_scalar(
            "insert into artifacts (id, title, expires_at, keep_hours, creator_kind, creator_id, creator_name,
                 owner_id, request_key)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9) on conflict (creator_id, request_key) do nothing returning id",
        )
        .bind(new_id(Kind::Artifact))
        .bind(&title)
        .bind(end)
        .bind(keep_hours)
        .bind(holder.kind())
        .bind(holder.id())
        .bind(&actor.name)
        .bind(owner)
        .bind(new.key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(Error::internal)?;
        let Some(id) = id else {
            return sqlx::query_scalar(
                "select id from artifacts where creator_id = $1 and request_key = $2",
            )
            .bind(holder.id())
            .bind(new.key)
            .fetch_one(&mut *tx)
            .await
            .map_err(Error::internal);
        };
        principals::note(&mut *tx, holder.kind(), holder.id(), &actor.name, None).await?;
        set_grant(&mut *tx, &id, &holder.clone().into(), Right::Edit).await?;
        commit(tx).await?;
        Ok(id)
    }

    pub async fn artifact(&self, id: &str) -> Result<Artifact> {
        let mut found = self.artifacts(&[id.to_owned()]).await?;
        match found.pop() {
            Some(artifact) => Ok(artifact),
            None => {
                let mut connection = self.pool.acquire().await.map_err(Error::internal)?;
                Err(missing(&mut connection, id).await)
            }
        }
    }

    /// Those of the artifacts that are there.
    pub async fn artifacts(&self, ids: &[String]) -> Result<Vec<Artifact>> {
        let mut connection = self.snapshot().await?;
        let rows: Vec<ArtifactRow> =
            sqlx::query_as("select * from artifacts where id = any($1) and expires_at > now()")
                .bind(ids)
                .fetch_all(&mut *connection)
                .await
                .map_err(Error::internal)?;
        assembled(&mut connection, rows).await
    }

    /// The groups anything is shared with.
    pub async fn groups_in_use(&self) -> Result<HashSet<String>> {
        let groups: Vec<String> =
            sqlx::query_scalar("select distinct recipient_id from grants where kind = 'group'")
                .fetch_all(&self.pool)
                .await
                .map_err(Error::internal)?;
        Ok(groups.into_iter().collect())
    }

    /// Artifacts a person can open, the ones changed last first. Without files an artifact is listed only for its
    /// owner.
    pub async fn artifacts_of_person(
        &self,
        person_id: &str,
        groups: &HashSet<String>,
        view: View,
        query: Query<'_>,
    ) -> Result<Vec<Artifact>> {
        let groups: Vec<&String> = groups.iter().collect();
        let view = match view {
            View::Mine => "mine",
            View::Shared => "shared",
            View::All => "all",
        };
        let (changed_at, id) = query.place();
        let mut connection = self.snapshot().await?;
        let rows: Vec<ArtifactRow> = sqlx::query_as(
            "select a.* from artifacts a
             where a.id in (
                 select artifact_id from grants
                 where (kind = 'person' and recipient_id = $1) or (kind = 'group' and recipient_id = any($2))
                    or kind = 'organisation')
               and a.expires_at > now() and (a.current_number is not null or a.owner_id = $1)
               and case $3 when 'mine' then a.owner_id = $1
                           when 'shared' then a.owner_id is distinct from $1
                           else true end
               and strpos(lower(a.title), lower($4)) > 0
               and ($5::timestamptz is null or (a.changed_at, a.id) < ($5, $6))
             order by a.changed_at desc, a.id desc limit $7",
        )
        .bind(person_id)
        .bind(groups)
        .bind(view)
        .bind(query.text)
        .bind(changed_at)
        .bind(id)
        .bind(i64::from(query.limit))
        .fetch_all(&mut *connection)
        .await
        .map_err(Error::internal)?;
        assembled(&mut connection, rows).await
    }

    /// Everything a crew was given or made, the ones changed last first. Whether a pass still works is for the
    /// caller to check.
    pub async fn artifacts_of_crew(&self, crew_id: &str) -> Result<Vec<Artifact>> {
        let mut connection = self.snapshot().await?;
        let rows: Vec<ArtifactRow> = sqlx::query_as(
            "select a.* from artifacts a where a.expires_at > now() and a.id in (
                 select artifact_id from grants where kind = 'crew' and recipient_id = $1
                 union select artifact_id from passes where crew_id = $1)
             order by a.changed_at desc, a.id desc",
        )
        .bind(crew_id)
        .fetch_all(&mut *connection)
        .await
        .map_err(Error::internal)?;
        assembled(&mut connection, rows).await
    }

    /// The files of a version, by their paths.
    pub async fn files(&self, artifact_id: &str, number: u32) -> Result<Vec<File>> {
        let rows: Vec<(String, i64, String)> = sqlx::query_as(
            "select f.path, b.size, b.sha256 from files f
             join blobs b on b.id = f.blob_id join versions v on v.id = f.version_id
             where v.artifact_id = $1 and v.number = $2 order by f.path collate \"C\"",
        )
        .bind(artifact_id)
        .bind(i64::from(number))
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)?;
        Ok(rows.into_iter().map(crate::uploads::file).collect())
    }

    pub async fn set_title(&self, asking: Asking<'_>, id: &str, title: &str) -> Result<()> {
        let title = text::title(title)?;
        let mut tx = self.begin().await?;
        locked(&mut tx, id).await?.check(asking, Right::Edit)?;
        sqlx::query("update artifacts set title = $2, changed_at = now() where id = $1")
            .bind(id)
            .bind(title)
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
        commit(tx).await
    }

    /// Moves the end to `stay` from now, or as far as the terms allow. An earlier end is possible, too; an end that
    /// was set under longer terms does not move by itself.
    pub async fn extend(
        &self,
        asking: Asking<'_>,
        id: &str,
        stay: Option<Duration>,
    ) -> Result<Timestamp> {
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        artifact.check(asking, Right::Edit)?;
        let now = Timestamp::now();
        let longest = now + artifact.terms.longest(artifact.facts.is_open_to_people());
        let latest = longest.max(artifact.row.expires_at.into());
        let end = stay.map_or(latest, |stay| (now + stay).min(latest));
        sqlx::query("update artifacts set expires_at = $2 where id = $1")
            .bind(id)
            .bind(OffsetDateTime::from(end))
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
        commit(tx).await?;
        Ok(end)
    }

    pub async fn delete_artifact(&self, asking: Asking<'_>, id: &str) -> Result<()> {
        let mut tx = self.begin().await?;
        locked(&mut tx, id).await?.check(asking, Right::Edit)?;
        bury(&mut tx, id, false).await?;
        commit(tx).await
    }
}
