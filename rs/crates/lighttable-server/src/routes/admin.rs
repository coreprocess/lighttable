//! What admins do. They see everything about artifacts except what is in them.

use std::sync::Arc;

use axum::{Json, extract::State, http::StatusCode};
use lighttable_core::{Timestamp, access::Person, text};
use lighttable_db::{admin, artifacts::Cursor};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::{DONE, Page, artifacts::page};
use crate::{
    AppState, actions,
    error::{ApiError, ApiResult, Body, Failures, Ids, Params},
    identity::Caller,
};

const MAX_REASON_CHARS: usize = 500;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OverviewQuery {
    /// Part of the title.
    #[serde(default)]
    pub q: String,
    /// Only what people can open and nobody with an account looks after.
    #[serde(default)]
    pub without_person: bool,
    /// `next` of the page before.
    pub after: Option<String>,
    /// 50 when absent, at most 200.
    pub limit: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Overview {
    pub id: String,
    pub title: String,
    pub creator_name: String,
    /// People who may edit it and still have an account.
    pub editors: Vec<Person>,
    pub is_open_to_people: bool,
    /// How many can open it beside these editors: people with an account, groups, the organisation and crews.
    pub others: u32,
    pub changed_at: Timestamp,
    pub expires_at: Timestamp,
    /// What it takes in the store, all versions together.
    pub bytes: u64,
}

impl From<admin::Overview> for Overview {
    fn from(row: admin::Overview) -> Self {
        Self {
            id: row.id,
            title: row.title,
            creator_name: row.creator_name,
            editors: row.editors,
            is_open_to_people: row.is_open_to_people,
            others: row.recipients,
            changed_at: row.changed_at,
            expires_at: row.expires_at,
            bytes: row.bytes,
        }
    }
}

/// All artifacts, the ones changed last first.
#[utoipa::path(get, path = "/v1/admin/artifacts", params(OverviewQuery),
    responses((status = 200, body = Page<Overview>), Failures))]
pub async fn overview(
    State(state): State<Arc<AppState>>,
    Params(query): Params<OverviewQuery>,
) -> ApiResult<Json<Page<Overview>>> {
    let page = page(&query.q, query.after.as_deref(), query.limit)?;
    let limit = page.limit as usize;
    let rows = state.db.overview(page, query.without_person).await?;
    let last = rows.last().filter(|_| rows.len() == limit);
    let next = last.map(|row| Cursor {
        changed_at: row.changed_at,
        id: row.id.clone(),
    });
    Ok(Json(Page {
        next: next.map(|place| place.to_string()),
        data: rows.into_iter().map(Into::into).collect(),
        is_incomplete: false,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    /// Who looks after the artifact from now on.
    pub person_id: String,
    /// For the log.
    pub reason: String,
}

/// For the log; nobody does this without one.
fn reason(text: &str) -> ApiResult<String> {
    let reason = text::clip(&text::line(text), MAX_REASON_CHARS);
    if reason.is_empty() {
        return Err(ApiError::invalid("Say why; the reason goes into the log."));
    }
    Ok(reason)
}

/// Gives an artifact to a person, who may edit it from then on. Editors without an account lose their right.
/// Admins give it to themselves only when nobody with an account may edit it.
#[utoipa::path(put, path = "/v1/admin/artifacts/{id}/editor", params(("id" = String, Path)),
    request_body = Transfer, responses((status = 204), Failures))]
pub async fn transfer(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Body(transfer): Body<Transfer>,
) -> ApiResult<StatusCode> {
    let reason = reason(&transfer.reason)?;
    let person = actions::member(&state, &transfer.person_id).await?;
    let admin = caller.actor.holder.id();
    state.db.transfer(admin, &id, &person).await?;
    tracing::info!(target: "audit", action = "transfer", artifact = id, id = admin, to = person.id, reason);
    Ok(DONE)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Reason {
    /// For the log.
    pub reason: String,
}

/// Deletes an artifact with all its versions, for good.
#[utoipa::path(delete, path = "/v1/admin/artifacts/{id}", params(("id" = String, Path), Reason),
    responses((status = 204), Failures))]
pub async fn delete_any(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Params(why): Params<Reason>,
) -> ApiResult<StatusCode> {
    let reason = reason(&why.reason)?;
    state.db.delete_as_admin(&id).await?;
    let admin = caller.actor.holder.id();
    tracing::info!(target: "audit", action = "delete_as_admin", artifact = id, id = admin, reason);
    Ok(DONE)
}
