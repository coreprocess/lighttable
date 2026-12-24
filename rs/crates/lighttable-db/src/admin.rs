//! What admins see and do: everything about artifacts except what is in them.

use lighttable_core::{
    Error, Result, Timestamp,
    access::{Person, Recipient, Right},
    directory::DirectoryPerson,
};
use sqlx::FromRow;
use time::OffsetDateTime;

use crate::{
    Db,
    artifacts::{Query, bury, locked, set_grant},
    commit, principals,
};

/// An artifact as admins see it.
#[derive(Debug, Clone)]
pub struct Overview {
    pub id: String,
    pub title: String,
    pub creator_name: String,
    /// People who may edit it and still have an account.
    pub editors: Vec<Person>,
    pub is_open_to_people: bool,
    /// How many others it is shared with: people, groups, the organisation and crews.
    pub recipients: u32,
    pub changed_at: Timestamp,
    pub expires_at: Timestamp,
    /// Of all versions together.
    pub bytes: u64,
}

#[derive(FromRow)]
struct Row {
    id: String,
    title: String,
    creator_name: String,
    editor_ids: Vec<String>,
    editor_names: Vec<String>,
    is_open: bool,
    recipients: i64,
    changed_at: OffsetDateTime,
    expires_at: OffsetDateTime,
    bytes: i64,
}

impl Db {
    /// All artifacts, the ones changed last first; with `without_person` only those shared with people of which no
    /// editor has an account any more.
    pub async fn overview(&self, query: Query<'_>, without_person: bool) -> Result<Vec<Overview>> {
        let rows: Vec<Row> = sqlx::query_as(
            "select a.id, a.title, a.creator_name, a.changed_at, a.expires_at,
                 e.ids as editor_ids, e.names as editor_names, g.is_open, g.recipients,
                 (select coalesce(sum(size), 0)::bigint from blobs b
                  where b.artifact_id = a.id and b.state = 'stored') as bytes
             from artifacts a
             cross join lateral (
                 select coalesce(array_agg(p.id order by p.name, p.id), '{}') as ids,
                     coalesce(array_agg(p.name order by p.name, p.id), '{}') as names
                 from grants x join principals p on p.kind = x.kind and p.id = x.recipient_id
                 where x.artifact_id = a.id and x.kind = 'person' and x.access = 'edit' and p.gone_since is null) e
             cross join lateral (
                 select coalesce(bool_or(kind <> 'crew'), false) as is_open,
                     count(*) - cardinality(e.ids) as recipients
                 from grants where artifact_id = a.id) g
             where a.expires_at > now() and strpos(lower(a.title), lower($1)) > 0
               and (not $2 or (g.is_open and cardinality(e.ids) = 0))
               and ($3::text is null or (a.changed_at, a.id) < (select changed_at, id from artifacts where id = $3))
             order by a.changed_at desc, a.id desc limit $4",
        )
        .bind(query.text)
        .bind(without_person)
        .bind(query.after)
        .bind(i64::from(query.limit))
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)?;
        let overviews = rows.into_iter().map(|row| Overview {
            id: row.id,
            title: row.title,
            creator_name: row.creator_name,
            editors: std::iter::zip(row.editor_ids, row.editor_names)
                .map(|(id, name)| Person { id, name })
                .collect(),
            is_open_to_people: row.is_open,
            recipients: u32::try_from(row.recipients).unwrap_or_default(),
            changed_at: row.changed_at.into(),
            expires_at: row.expires_at.into(),
            bytes: row.bytes.unsigned_abs(),
        });
        Ok(overviews.collect())
    }

    /// Gives an artifact into the hands of a person. Editors without an account lose their right.
    pub async fn transfer(&self, id: &str, to: &DirectoryPerson) -> Result<()> {
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        principals::note(&mut *tx, "person", &to.id, &to.name, to.mail.as_deref()).await?;
        let person = Recipient::Person(to.id.clone());
        set_grant(&mut *tx, id, &person, Right::Edit).await?;
        sqlx::query(
            "delete from grants g using principals p
             where g.artifact_id = $1 and g.kind = 'person' and p.kind = 'person' and p.id = g.recipient_id
               and p.gone_since is not null and p.id <> $2",
        )
        .bind(id)
        .bind(&to.id)
        .execute(&mut *tx)
        .await
        .map_err(Error::internal)?;
        sqlx::query(
            "update artifacts set owner_id = $2, expires_at = $3, changed_at = now() where id = $1",
        )
        .bind(id)
        .bind(&to.id)
        .bind(artifact.renewed_end(true))
        .execute(&mut *tx)
        .await
        .map_err(Error::internal)?;
        commit(tx).await
    }

    pub async fn delete_as_admin(&self, id: &str) -> Result<()> {
        let mut tx = self.begin().await?;
        locked(&mut tx, id).await?;
        bury(&mut tx, id, false).await?;
        commit(tx).await
    }
}
