//! What crews are given in messages, and what stays when a crew goes.

use lighttable_core::{
    Error, Result,
    access::{Recipient, Right},
};

use crate::{
    Asking, Db,
    artifacts::{bury, locked},
    commit, principals,
};

/// The crew an address was sent to.
pub struct Receiver<'a> {
    pub id: &'a str,
    pub name: &'a str,
}

impl Db {
    /// Lets a crew use an artifact as long as whoever asks may do the same. Giving more than once keeps the stronger
    /// right.
    pub async fn pass(
        &self,
        asking: Asking<'_>,
        id: &str,
        to: &Receiver<'_>,
        right: Right,
    ) -> Result<()> {
        let from = &asking.actor.holder;
        let mut tx = self.begin().await?;
        locked(&mut tx, id).await?.check(asking, right)?;
        principals::note(&mut *tx, "crew", to.id, to.name, None).await?;
        principals::note(&mut *tx, from.kind(), from.id(), &asking.actor.name, None).await?;
        let is_own = Recipient::from(from.clone()) == Recipient::Crew(to.id.to_owned());
        if !is_own {
            sqlx::query(
                "insert into passes (artifact_id, crew_id, from_kind, from_id, access) values ($1, $2, $3, $4, $5)
                 on conflict (artifact_id, crew_id, from_kind, from_id) do update set access = excluded.access
                 where passes.access = 'read'",
            )
            .bind(id)
            .bind(to.id)
            .bind(from.kind())
            .bind(from.id())
            .bind(right.name())
            .execute(&mut *tx)
            .await
            .map_err(Error::internal)?;
        }
        commit(tx).await
    }

    /// A crew was deleted: what only it could open goes with it, the rest stays with the others. Returns what went.
    pub async fn forget_crew(&self, crew_id: &str) -> Result<Vec<String>> {
        let ids: Vec<String> = sqlx::query_scalar(
            "select artifact_id from grants where kind = 'crew' and recipient_id = $1
             union select artifact_id from passes where crew_id = $1 or (from_kind = 'crew' and from_id = $1)
             order by 1",
        )
        .bind(crew_id)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::internal)?;
        let mut deleted = Vec::new();
        for id in ids {
            let mut tx = self.begin().await?;
            let artifact = match locked(&mut tx, &id).await {
                Ok(artifact) => artifact,
                Err(Error::NotFound(_) | Error::Ended { .. }) => continue,
                Err(error) => return Err(error),
            };
            let own = Recipient::Crew(crew_id.to_owned());
            if artifact.facts.grants.iter().all(|grant| grant.to == own) {
                bury(&mut tx, &id, false).await?;
                commit(tx).await?;
                deleted.push(id);
                continue;
            }
            for query in [
                "delete from grants where artifact_id = $1 and kind = 'crew' and recipient_id = $2",
                "delete from passes where artifact_id = $1
                 and (crew_id = $2 or (from_kind = 'crew' and from_id = $2))",
            ] {
                sqlx::query(query)
                    .bind(&id)
                    .bind(crew_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(Error::internal)?;
            }
            commit(tx).await?;
        }
        sqlx::query("delete from principals where kind = 'crew' and id = $1")
            .bind(crew_id)
            .execute(&self.pool)
            .await
            .map_err(Error::internal)?;
        Ok(deleted)
    }
}
