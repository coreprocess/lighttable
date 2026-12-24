//! What somebody may do with an artifact, with the help of the directory where grants name groups or the whole
//! organisation.

use std::collections::HashSet;

use lighttable_core::{
    access::{Actor, Facts, Holder, Members, Right},
    artifact::Artifact,
    directory::DirectoryError,
};
use lighttable_db::Asking;

use crate::{
    AppState,
    error::{ApiError, ApiResult, ErrorKind},
    identity::Caller,
};

/// An artifact somebody may open.
pub struct Opened {
    pub artifact: Artifact,
    pub members: Members,
    pub right: Right,
}

impl Opened {
    pub const fn asking<'a>(&'a self, actor: &'a Actor) -> Asking<'a> {
        Asking {
            actor,
            members: &self.members,
        }
    }
}

/// What the directory knows that decides about `holder`. Guests and people without an account belong to nothing.
///
/// It is asked only if the answer can matter; with `is_enough` nothing beyond the needed right matters. When it cannot
/// be reached, a right that does not depend on its answer still works.
pub async fn members(
    state: &AppState,
    facts: &Facts,
    holder: &Holder,
    is_member: bool,
    needed: Right,
    is_enough: bool,
) -> ApiResult<Members> {
    let by_name = facts.right_of(holder, &Members::default());
    let groups = facts.groups();
    let settled = if is_enough { needed } else { Right::Edit };
    let is_settled = by_name >= Some(settled);
    if is_settled || (groups.is_empty() && !facts.is_for_organisation()) {
        return Ok(Members::default());
    }
    let mut members = Members::default();
    let mut failure: Option<DirectoryError> = None;
    for person in facts.people_behind(holder) {
        let is_known = is_member && *holder == Holder::Person(person.clone());
        let belongs = if is_known {
            Ok(true)
        } else {
            let found = state.directory.person(&person).await;
            found.map(|found| found.is_some_and(|found| !found.is_guest))
        };
        let theirs = match belongs {
            Ok(false) => continue,
            Ok(true) if groups.is_empty() => Ok(HashSet::new()),
            Ok(true) => state.directory.groups_of(&person, &groups).await,
            Err(error) => {
                failure = Some(error);
                continue;
            }
        };
        members.insert(
            &person,
            true,
            theirs.unwrap_or_else(|error| {
                failure = Some(error);
                HashSet::new()
            }),
        );
    }
    match failure {
        Some(error) if facts.right_of(holder, &members) < Some(needed) => Err(error.into()),
        Some(error) => {
            tracing::warn!(%error, "the directory did not answer; what is known without it decides");
            Ok(members)
        }
        None => Ok(members),
    }
}

pub fn no_access() -> ApiError {
    ApiError::new(
        ErrorKind::PermissionError,
        "You have no access to this artifact.",
    )
}

/// The artifact, if the caller has at least the right they need.
pub async fn open(state: &AppState, caller: &Caller, id: &str, needed: Right) -> ApiResult<Opened> {
    look(state, caller, id, needed, false).await
}

/// Like `open`, for what is asked again for every file: whether there is more than the needed right is not found out.
pub async fn admit(
    state: &AppState,
    caller: &Caller,
    id: &str,
    needed: Right,
) -> ApiResult<Opened> {
    look(state, caller, id, needed, true).await
}

async fn look(
    state: &AppState,
    caller: &Caller,
    id: &str,
    needed: Right,
    is_enough: bool,
) -> ApiResult<Opened> {
    let mut artifact = state.db.artifact(id).await?;
    let holder = &caller.actor.holder;
    if let Holder::Person(person_id) = holder
        && artifact.facts.gone.remove(person_id)
    {
        state.db.note_return(person_id).await?;
    }
    let is_member = caller.is_member;
    let members = members(state, &artifact.facts, holder, is_member, needed, is_enough).await?;
    let right = artifact.facts.right_of(holder, &members);
    match right {
        Some(right) if right >= needed => Ok(Opened {
            artifact,
            members,
            right,
        }),
        Some(_) => Err(ApiError::new(
            ErrorKind::PermissionError,
            "You may only read this artifact, not change it.",
        )),
        None => Err(no_access()),
    }
}
