//! What somebody may do with an artifact, with the help of the directory where grants name groups or the whole
//! organisation.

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

/// What the directory knows that decides about `holder`. It is asked only if the answer can matter: when it cannot be
/// reached, a right that was given by name still works.
pub async fn members(
    state: &AppState,
    facts: &Facts,
    holder: &Holder,
    is_member: bool,
    needed: Right,
) -> ApiResult<Members> {
    let by_name = facts.right_of(holder, &Members::default());
    let groups = facts.groups();
    let is_settled = by_name == Some(Right::Edit);
    if is_settled || (groups.is_empty() && !facts.is_for_organisation()) {
        return Ok(Members::default());
    }
    let mut members = Members::default();
    for person in facts.people_behind(holder) {
        let is_known = is_member && *holder == Holder::Person(person.clone());
        let asked = async {
            let is_in_organisation = is_known
                || (facts.is_for_organisation()
                    && state
                        .directory
                        .person(&person)
                        .await?
                        .is_some_and(|person| !person.is_guest));
            let theirs = match groups.is_empty() {
                true => groups.clone(),
                false => state.directory.groups_of(&person, &groups).await?,
            };
            Ok::<_, DirectoryError>((is_in_organisation, theirs))
        };
        match asked.await {
            Ok((is_in_organisation, theirs)) => members.insert(&person, is_in_organisation, theirs),
            Err(error) if by_name >= Some(needed) => {
                tracing::warn!(%error, "the directory was not asked; what was given by name decides");
                return Ok(Members::default());
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(members)
}

pub fn no_access() -> ApiError {
    ApiError::new(
        ErrorKind::PermissionError,
        "You have no access to this artifact.",
    )
}

/// The artifact, if the caller has at least the right they need.
pub async fn open(state: &AppState, caller: &Caller, id: &str, needed: Right) -> ApiResult<Opened> {
    let artifact = state.db.artifact(id).await?;
    let holder = &caller.actor.holder;
    let members = members(state, &artifact.facts, holder, caller.is_member, needed).await?;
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
