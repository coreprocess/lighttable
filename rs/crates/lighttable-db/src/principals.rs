//! The names of people, groups and crews. They are kept so that lists need no directory.

use std::time::Duration;

use lighttable_core::{Error, Result, Timestamp, access::Recipient, directory::DirectoryPerson};
use sqlx::PgExecutor;
use time::OffsetDateTime;

use crate::Db;

const AGAIN_AFTER: Duration = Duration::from_secs(60 * 60);

/// Notes the name somebody has now; so they are there. Who has no mail address yet is looked up soon.
pub(crate) async fn note(
    executor: impl PgExecutor<'_>,
    kind: &str,
    id: &str,
    name: &str,
    mail: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "insert into principals (kind, id, name, mail, checked_at)
         values ($1, $2, $3, $4, case when $4 is null then 'epoch' else now() end)
         on conflict (kind, id) do update set name = excluded.name, mail = coalesce(excluded.mail, principals.mail),
             gone_since = null
         where (principals.name, principals.mail, principals.gone_since) is distinct from
               (excluded.name, coalesce(excluded.mail, principals.mail), null)",
    )
    .bind(kind)
    .bind(id)
    .bind(name)
    .bind(mail)
    .execute(executor)
    .await
    .map_err(Error::internal)?;
    Ok(())
}

impl Db {
    pub async fn note_principal(
        &self,
        who: &Recipient,
        name: &str,
        mail: Option<&str>,
    ) -> Result<()> {
        note(&self.pool, who.kind(), who.id(), name, mail).await
    }

    /// Somebody who was taken for gone is there after all.
    pub async fn note_return(&self, person_id: &str) -> Result<()> {
        sqlx::query("update principals set gone_since = null where kind = 'person' and id = $1")
            .bind(person_id)
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        Ok(())
    }

    pub async fn principal_name(&self, who: &Recipient) -> Result<Option<String>> {
        sqlx::query_scalar("select name from principals where kind = $1 and id = $2")
            .bind(who.kind())
            .bind(who.id())
            .fetch_optional(&self.pool)
            .await
            .map_err(Error::internal)
    }

    /// People something is shared with, or who gave something to a crew, whom nobody looked up for `age`. Asking claims them, so that several pods do
    /// not look up the same ones; who is not found out about is asked for again after an hour.
    pub async fn claim_people_to_check(&self, age: Duration, limit: i64) -> Result<Vec<String>> {
        let before: OffsetDateTime = (Timestamp::now() - age).into();
        sqlx::query_scalar(
            "update principals set checked_at = $3 where kind = 'person' and id in (
                 select p.id from principals p
                 where p.kind = 'person' and p.checked_at < $1
                   and (exists (select from grants g where g.kind = 'person' and g.recipient_id = p.id)
                     or exists (select from passes s where s.from_kind = 'person' and s.from_id = p.id))
                 order by p.checked_at limit $2 for update skip locked)
             returning id",
        )
        .bind(before)
        .bind(limit)
        .bind(before + AGAIN_AFTER)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)
    }

    /// What the directory says about a person; nothing when it does not have them any more.
    pub async fn set_checked(&self, id: &str, found: Option<&DirectoryPerson>) -> Result<()> {
        sqlx::query(
            "update principals set name = coalesce($2, name), mail = coalesce($3, mail), checked_at = now(),
                 gone_since = case when $2 is null then coalesce(gone_since, now()) end
             where kind = 'person' and id = $1",
        )
        .bind(id)
        .bind(found.map(|person| person.name.as_str()))
        .bind(found.and_then(|person| person.mail.as_deref()))
        .execute(&self.pool)
        .await
        .map_err(Error::internal)?;
        Ok(())
    }
}
