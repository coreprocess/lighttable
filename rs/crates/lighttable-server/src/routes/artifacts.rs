//! Artifacts.

use std::sync::Arc;

use axum::{Json, extract::State, http::StatusCode};
use lighttable_core::{
    Timestamp,
    access::{Recipient, Right},
    artifact::{File, Version},
};
use lighttable_db::artifacts::{New, Query, View};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::{DONE, List, Page};
use crate::{
    AppState,
    actions::{self, Link},
    content,
    error::{ApiError, ApiResult, Body, Failures, Ids, Params},
    identity::Caller,
    shape::{Details, Summary},
};

const PAGE: u32 = 50;
const MAX_PAGE: u32 = 200;

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    /// The person's own.
    Mine,
    /// Of others: shared with the person, a group of theirs or the whole organisation.
    Shared,
    #[default]
    All,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// Crews have one list, whatever is asked for.
    #[serde(default)]
    #[param(inline)]
    pub view: Which,
    /// Part of the title.
    #[serde(default)]
    pub q: String,
    /// `next` of the page before.
    pub after: Option<String>,
    /// 50 when absent, at most 200.
    pub limit: Option<u32>,
}

/// What the caller can open, the ones changed last first.
#[utoipa::path(get, path = "/v1/artifacts", params(ListQuery),
    responses((status = 200, body = Page<Summary>), Failures))]
pub async fn list(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Params(query): Params<ListQuery>,
) -> ApiResult<Json<Page<Summary>>> {
    let view = match query.view {
        Which::Mine => View::Mine,
        Which::Shared => View::Shared,
        Which::All => View::All,
    };
    let page = page(&query.q, query.after.as_deref(), query.limit)?;
    let listed = actions::list(&state, &caller, view, page).await?;
    Ok(Json(Page {
        data: listed.summaries,
        next: listed.next.map(|place| place.to_string()),
        is_incomplete: listed.is_incomplete,
    }))
}

pub fn page<'a>(text: &'a str, after: Option<&str>, limit: Option<u32>) -> ApiResult<Query<'a>> {
    Ok(Query {
        text: text.trim(),
        after: after.map(str::parse).transpose()?,
        limit: limit.unwrap_or(PAGE).clamp(1, MAX_PAGE),
    })
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewArtifact {
    pub title: String,
    /// How long it stays; as long as possible when absent.
    pub keep_hours: Option<u32>,
    /// A request that is repeated with the same key finds the artifact the first one created.
    pub key: Option<String>,
}

/// Creates an artifact without files; an upload link fills it. Without a completed upload it disappears after a few
/// hours.
#[utoipa::path(post, path = "/v1/artifacts", request_body = NewArtifact,
    responses((status = 201, body = Summary), Failures))]
pub async fn create(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Body(new): Body<NewArtifact>,
) -> ApiResult<(StatusCode, Json<Summary>)> {
    let new = New {
        title: &new.title,
        keep_hours: new.keep_hours,
        key: new.key.as_deref(),
    };
    let created = actions::create(&state, &caller, new).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[utoipa::path(get, path = "/v1/artifacts/{id}", params(("id" = String, Path)),
    responses((status = 200, body = Details), Failures))]
pub async fn get(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
) -> ApiResult<Json<Details>> {
    actions::details(&state, &caller, &id).await.map(Json)
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub title: String,
}

#[utoipa::path(patch, path = "/v1/artifacts/{id}", params(("id" = String, Path)), request_body = Rename,
    responses((status = 204), Failures))]
pub async fn rename(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Body(rename): Body<Rename>,
) -> ApiResult<StatusCode> {
    actions::set_title(&state, &caller, &id, &rename.title).await?;
    Ok(DONE)
}

/// Deletes the artifact with all its versions, for good.
#[utoipa::path(delete, path = "/v1/artifacts/{id}", params(("id" = String, Path)),
    responses((status = 204), Failures))]
pub async fn delete(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
) -> ApiResult<StatusCode> {
    actions::delete(&state, &caller, &id).await?;
    Ok(DONE)
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(tag = "direction", rename_all = "snake_case", deny_unknown_fields)]
pub enum NewLink {
    /// Reads one version.
    Read {
        /// The current one when absent. Older ones are for editors.
        version: Option<u32>,
    },
    /// Fills one new version, which replaces the current one when it is complete.
    Upload {
        /// The version the caller worked from; required once there is one. If it is not the current one any more, the
        /// link is refused.
        based_on: Option<u32>,
        /// Starts with the files of the current version instead of none.
        #[serde(default)]
        keep_files: bool,
    },
}

/// A link for a program, valid for one hour and as long as the caller has the right. `spec/links.md` describes what
/// programs do with it.
#[utoipa::path(post, path = "/v1/artifacts/{id}/links", params(("id" = String, Path)), request_body = NewLink,
    responses((status = 201, body = Link), Failures))]
pub async fn link(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Body(link): Body<NewLink>,
) -> ApiResult<(StatusCode, Json<Link>)> {
    let link = match link {
        NewLink::Read { version } => actions::read_link(&state, &caller, &id, version).await?,
        NewLink::Upload {
            based_on,
            keep_files,
        } => actions::upload_link(&state, &caller, &id, based_on, keep_files).await?,
    };
    Ok((StatusCode::CREATED, Json(link)))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// The current version when absent. Older ones are for editors.
    pub version: Option<u32>,
}

/// Where a browser finds the files of one version.
#[derive(Debug, Serialize, ToSchema)]
pub struct Sight {
    /// The files are at `<base>files/<path>`, all of them together at `<base>all.zip`. With `?download` a browser
    /// saves a file instead of showing it.
    pub base: String,
    pub expires_at: Timestamp,
    pub version: Version,
    pub files: Vec<File>,
}

/// Opens a version for a browser: its files can be loaded without a header for some hours, as long as the person has
/// the right.
#[utoipa::path(post, path = "/v1/artifacts/{id}/view", params(("id" = String, Path)), request_body = Look,
    responses((status = 200, body = Sight), Failures))]
pub async fn view(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Body(look): Body<Look>,
) -> ApiResult<Json<Sight>> {
    content::open(&state, &caller, &id, look.version)
        .await
        .map(Json)
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    /// From now on; as long as possible when absent.
    pub hours: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct End {
    pub expires_at: Timestamp,
}

/// Moves the end.
#[utoipa::path(post, path = "/v1/artifacts/{id}/extend", params(("id" = String, Path)), request_body = Extension,
    responses((status = 200, body = End), Failures))]
pub async fn extend(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Body(extension): Body<Extension>,
) -> ApiResult<Json<End>> {
    let expires_at = actions::extend(&state, &caller, &id, extension.hours).await?;
    Ok(Json(End { expires_at }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct Share {
    #[serde(flatten)]
    pub to: Recipient,
    pub right: Right,
    /// The name of a crew, from the service that runs it.
    pub name: Option<String>,
}

/// Gives somebody a right, or changes the one they have.
#[utoipa::path(put, path = "/v1/artifacts/{id}/grants", params(("id" = String, Path)), request_body = Share,
    responses((status = 204), Failures))]
pub async fn share(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Body(share): Body<Share>,
) -> ApiResult<StatusCode> {
    actions::share(&state, &caller, &id, share.to, share.right, share.name).await?;
    Ok(DONE)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Unshare {
    /// `person`, `group`, `organisation` or `crew`.
    pub kind: String,
    /// Not for the organisation.
    #[serde(default)]
    pub id: String,
}

/// Takes a right away; from a crew also what it was given in messages.
#[utoipa::path(delete, path = "/v1/artifacts/{id}/grants", params(("id" = String, Path), Unshare),
    responses((status = 204), Failures))]
pub async fn unshare(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
    Params(from): Params<Unshare>,
) -> ApiResult<StatusCode> {
    let from = Recipient::from_parts(&from.kind, &from.id).ok_or_else(|| {
        ApiError::invalid("kind: person, group, organisation or crew, with its id")
    })?;
    actions::unshare(&state, &caller, &id, &from).await?;
    Ok(DONE)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Contact {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail: Option<String>,
}

/// Whom somebody without access can ask for it: the people who may share the artifact. Its address is known only to
/// those who were given it.
#[utoipa::path(get, path = "/v1/artifacts/{id}/contacts", params(("id" = String, Path)),
    responses((status = 200, body = List<Contact>), Failures))]
pub async fn contacts(
    State(state): State<Arc<AppState>>,
    Ids(id): Ids<String>,
) -> ApiResult<Json<List<Contact>>> {
    let facts = state.db.artifact(&id).await?.facts;
    let contacts = facts.editors().map(|grant| Contact {
        name: grant.name.clone(),
        mail: grant.mail.clone(),
    });
    Ok(Json(List {
        data: contacts.collect(),
    }))
}

/// All versions, the newest first; for editors.
#[utoipa::path(get, path = "/v1/artifacts/{id}/versions", params(("id" = String, Path)),
    responses((status = 200, body = List<Version>), Failures))]
pub async fn versions(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids(id): Ids<String>,
) -> ApiResult<Json<List<Version>>> {
    let data = actions::versions(&state, &caller, &id).await?;
    Ok(Json(List { data }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Restoration {
    /// The version the caller knows as the current one. If it is not any more, nothing is restored.
    pub based_on: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Restored {
    /// The number of the new version.
    pub version: u32,
}

/// Makes an old version the current one again, as a new version.
#[utoipa::path(post, path = "/v1/artifacts/{id}/versions/{number}/restore",
    params(("id" = String, Path), ("number" = u32, Path)), request_body = Restoration,
    responses((status = 200, body = Restored), Failures))]
pub async fn restore(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids((id, number)): Ids<(String, u32)>,
    Body(Restoration { based_on }): Body<Restoration>,
) -> ApiResult<Json<Restored>> {
    let version = actions::restore(&state, &caller, &id, number, based_on).await?;
    Ok(Json(Restored { version }))
}

/// Deletes an old version for good.
#[utoipa::path(delete, path = "/v1/artifacts/{id}/versions/{number}",
    params(("id" = String, Path), ("number" = u32, Path)), responses((status = 204), Failures))]
pub async fn delete_version(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Ids((id, number)): Ids<(String, u32)>,
) -> ApiResult<StatusCode> {
    actions::delete_version(&state, &caller, &id, number).await?;
    Ok(DONE)
}
