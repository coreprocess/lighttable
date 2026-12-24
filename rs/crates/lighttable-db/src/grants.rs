//! Sharing.

use lighttable_core::{
    Error, Result,
    access::{Facts, Grant, Recipient, Right},
};
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::{
    Asking, Db,
    artifacts::{Locked, locked, set_grant},
    commit, principals,
};

const NO_EDITOR: &str =
    "At least one person has to keep the right to edit. Give it to somebody else first.";

impl Db {
    /// Gives a right, or changes the one somebody has. `grant.name` and `grant.mail` are noted as they are now.
    pub async fn share(&self, asking: Asking<'_>, id: &str, grant: &Grant) -> Result<()> {
        if grant.to == Recipient::Organisation && grant.right == Right::Edit {
            return Err(Error::invalid(
                "The whole organisation can only be given the right to read.",
            ));
        }
        let mut tx = self.begin().await?;
        let mut artifact = locked(&mut tx, id).await?;
        artifact.check(asking, Right::Edit)?;
        if grant.to != Recipient::Organisation {
            let mail = grant.mail.as_deref();
            principals::note(&mut *tx, grant.to.kind(), grant.to.id(), &grant.name, mail).await?;
        }
        if let Recipient::Person(person_id) = &grant.to {
            // whoever is chosen from the directory has an account
            artifact.facts.gone.remove(person_id);
        }
        set_grant(&mut *tx, id, &grant.to, grant.right).await?;
        let mut facts = artifact.facts.clone();
        facts.grants.retain(|known| known.to != grant.to);
        facts.grants.push(grant.clone());
        if facts.is_open_to_people() && !facts.has_editor() {
            // people had an editor before: then the last one just gave the right away
            if artifact.facts.has_editor() {
                return Err(Error::conflict(NO_EDITOR));
            }
            facts
                .grants
                .push(give_to_starter(&mut tx, asking, id).await?);
        }
        if facts.is_open_to_people() && !artifact.facts.is_open_to_people() {
            open_to_people(&mut tx, asking, &artifact, &facts).await?;
        }
        touch(&mut tx, id).await?;
        commit(tx).await
    }

    /// Takes a right away; for a crew also what it was given in messages.
    pub async fn unshare(&self, asking: Asking<'_>, id: &str, from: &Recipient) -> Result<()> {
        let mut tx = self.begin().await?;
        let artifact = locked(&mut tx, id).await?;
        artifact.check(asking, Right::Edit)?;
        let mut facts = artifact.facts.clone();
        facts.grants.retain(|known| known.to != *from);
        if artifact.facts.has_editor() && !facts.has_editor() {
            return Err(Error::conflict(NO_EDITOR));
        }
        sqlx::query(
            "delete from grants where artifact_id = $1 and kind = $2 and recipient_id = $3",
        )
        .bind(id)
        .bind(from.kind())
        .bind(from.id())
        .execute(&mut *tx)
        .await
        .map_err(Error::internal)?;
        if let Recipient::Crew(crew_id) = from {
            sqlx::query("delete from passes where artifact_id = $1 and crew_id = $2")
                .bind(id)
                .bind(crew_id)
                .execute(&mut *tx)
                .await
                .map_err(Error::internal)?;
        }
        touch(&mut tx, id).await?;
        commit(tx).await
    }
}

/// A crew shares with people for the first time and names nobody who may edit: whoever started it does.
async fn give_to_starter(tx: &mut PgConnection, asking: Asking<'_>, id: &str) -> Result<Grant> {
    let Some(starter) = &asking.actor.started_by else {
        return Err(Error::invalid(
            "Give a person the right to edit first: somebody has to look after what people can open.",
        ));
    };
    principals::note(&mut *tx, "person", &starter.id, &starter.name, None).await?;
    let grant = Grant {
        to: Recipient::Person(starter.id.clone()),
        name: starter.name.clone(),
        mail: None,
        right: Right::Edit,
    };
    set_grant(tx, id, &grant.to, grant.right).await?;
    Ok(grant)
}

/// From now on it stays as long as what people make, and is somebody's own: the one's who started the crew if they
/// may edit it, or else another editor's.
async fn open_to_people(
    tx: &mut PgConnection,
    asking: Asking<'_>,
    artifact: &Locked,
    facts: &Facts,
) -> Result<()> {
    let starter = asking.actor.started_by.as_ref().map(|person| &person.id);
    let mut editors = facts.grants.iter().filter_map(|grant| match &grant.to {
        Recipient::Person(id) if grant.right == Right::Edit => Some(id),
        _ => None,
    });
    let first = editors.next();
    let owner = editors.find(|id| Some(*id) == starter).or(first);
    let end: OffsetDateTime = artifact.renewed_end(true);
    sqlx::query(
        "update artifacts set owner_id = coalesce(owner_id, $2), expires_at = $3 where id = $1",
    )
    .bind(&artifact.row.id)
    .bind(owner)
    .bind(end)
    .execute(tx)
    .await
    .map_err(Error::internal)?;
    Ok(())
}

pub(crate) async fn touch(tx: &mut PgConnection, id: &str) -> Result<()> {
    sqlx::query("update artifacts set changed_at = now() where id = $1")
        .bind(id)
        .execute(tx)
        .await
        .map_err(Error::internal)?;
    Ok(())
}
