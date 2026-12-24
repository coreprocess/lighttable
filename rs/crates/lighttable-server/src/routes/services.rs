//! For the service that runs agents: what crews get in messages, who can open what, and the end of a crew.

use std::sync::Arc;

use axum::{Json, extract::State, http::StatusCode};
use lighttable_core::access::{Holder, Right};
use lighttable_db::crews::Receiver;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{DONE, List};
use crate::{
    AppState, access, actions,
    error::{ApiResult, Body, ErrorKind, Failures, Ids},
    identity::Caller,
    shape::Details,
};

/// One message names no more artifacts than this.
const MAX_ARTIFACTS: usize = 50;
const MAX_RECIPIENTS: usize = 500;
/// More files of an artifact are not named to a crew: it finds them all when it opens it.
const MAX_FILES_NAMED: usize = 200;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Address {
    /// The artifact's ID, from an address in the message.
    pub id: String,
    /// `edit` for the address for editing.
    pub right: Right,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// The crew that receives the message.
    pub crew_name: String,
    pub artifacts: Vec<Address>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The crew can use it.
    Given,
    /// The sender cannot open it, so the crew gets nothing.
    NoAccess,
    /// It has expired or was deleted.
    Ended,
    Unknown,
    /// Nothing can be said now; worth another try.
    Unavailable,
}

impl Outcome {
    const fn of(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::PermissionError => Self::NoAccess,
            ErrorKind::ExpiredError | ErrorKind::DeletedError => Self::Ended,
            ErrorKind::NotFoundError | ErrorKind::InvalidRequestError => Self::Unknown,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Passed {
    pub id: String,
    pub outcome: Outcome,
    /// What the crew may do now; at most what the sender may.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<Right>,
    /// The artifact as the sender sees it, with its first 200 files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact: Option<Details>,
}

/// Lets a crew use the artifacts whose addresses are in a message to it, as long as the sender can. Who acts is the
/// sender. Doing it again changes nothing.
#[utoipa::path(post, path = "/v1/crews/{crew_id}/passes", params(("crew_id" = String, Path)),
    request_body = Message, responses((status = 200, body = List<Passed>), Failures))]
pub async fn pass(
    State(state): State<Arc<AppState>>,
    sender: Caller,
    Ids(crew_id): Ids<String>,
    Body(message): Body<Message>,
) -> ApiResult<Json<List<Passed>>> {
    check_count(message.artifacts.len(), MAX_ARTIFACTS, "artifacts")?;
    let to = Receiver {
        id: &crew_id,
        name: &message.crew_name,
    };
    let mut data = Vec::with_capacity(message.artifacts.len());
    for Address { id, right } in message.artifacts {
        let passed = async {
            let right = actions::pass(&state, &sender, &id, &to, right).await?;
            let mut artifact = actions::details(&state, &sender, &id).await?;
            artifact.files.truncate(MAX_FILES_NAMED);
            ApiResult::Ok((right, artifact))
        };
        data.push(match passed.await {
            Ok((right, artifact)) => Passed {
                id,
                outcome: Outcome::Given,
                right: Some(right),
                artifact: Some(artifact),
            },
            Err(error) => Passed {
                id,
                outcome: Outcome::of(error.kind()),
                right: None,
                artifact: None,
            },
        });
    }
    Ok(Json(List { data }))
}

fn check_count(count: usize, max: usize, what: &str) -> ApiResult<()> {
    if count > max {
        return Err(crate::error::ApiError::invalid(format!(
            "At most {max} {what} at once."
        )));
    }
    Ok(())
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Audience {
    pub artifacts: Vec<String>,
    /// Entra object IDs.
    #[serde(default)]
    pub people: Vec<String>,
    /// Entra object IDs of groups.
    #[serde(default)]
    pub groups: Vec<String>,
}

/// Who of the audience cannot open an artifact.
#[derive(Debug, Serialize, ToSchema)]
pub struct Reached {
    pub id: String,
    /// `given` when the caller can open it and the rest could be checked.
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub people_without_access: Vec<String>,
    /// Groups it is not shared with as a whole; some of their members may still have access. Guests in a group never
    /// have.
    pub groups_without_access: Vec<String>,
}

/// Which of these people and groups can open artifacts, before something is posted where they read. People ask only
/// about what they may edit: who may only read does not learn who else can.
#[utoipa::path(post, path = "/v1/reach", request_body = Audience,
    responses((status = 200, body = List<Reached>), Failures))]
pub async fn reach(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Body(audience): Body<Audience>,
) -> ApiResult<Json<List<Reached>>> {
    check_count(audience.artifacts.len(), MAX_ARTIFACTS, "artifacts")?;
    let recipients = audience.people.len() + audience.groups.len();
    check_count(recipients, MAX_RECIPIENTS, "people and groups")?;
    let mut data = Vec::with_capacity(audience.artifacts.len());
    for id in &audience.artifacts {
        let reached = reached(&state, &caller, id, &audience).await;
        data.push(reached.unwrap_or_else(|error| Reached {
            id: id.clone(),
            outcome: Outcome::of(error.kind()),
            title: None,
            people_without_access: Vec::new(),
            groups_without_access: Vec::new(),
        }));
    }
    Ok(Json(List { data }))
}

async fn reached(
    state: &AppState,
    caller: &Caller,
    id: &str,
    audience: &Audience,
) -> ApiResult<Reached> {
    let needed = if caller.is_service {
        Right::Read
    } else {
        Right::Edit
    };
    let artifact = access::open(state, caller, id, needed).await?.artifact;
    let facts = &artifact.facts;
    let mut people = Vec::new();
    for person in &audience.people {
        let holder = Holder::Person(person.clone());
        let members = access::members(state, facts, &holder, false, Right::Read, true).await?;
        if facts.right_of(&holder, &members).is_none() {
            people.push(person.clone());
        }
    }
    let shared = facts.groups();
    let is_reached = |group: &&String| facts.is_for_organisation() || shared.contains(*group);
    let groups = audience.groups.iter().filter(|group| !is_reached(group));
    Ok(Reached {
        id: artifact.id.clone(),
        outcome: Outcome::Given,
        title: Some(artifact.title.clone()),
        people_without_access: people,
        groups_without_access: groups.cloned().collect(),
    })
}

/// A crew was deleted. What only it could open is deleted, the rest stays with the others. Doing it again changes
/// nothing.
#[utoipa::path(delete, path = "/v1/crews/{crew_id}", params(("crew_id" = String, Path)),
    responses((status = 204), Failures))]
pub async fn forget(
    State(state): State<Arc<AppState>>,
    Ids(crew_id): Ids<String>,
) -> ApiResult<StatusCode> {
    let deleted = state.db.forget_crew(&crew_id).await?;
    tracing::info!(target: "audit", action = "forget_crew", id = crew_id, ?deleted);
    Ok(DONE)
}
