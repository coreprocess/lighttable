//! What a client has to know first: how to sign in, who one is, how long things stay and how much there may be.

use std::sync::Arc;

use axum::{Json, extract::State};
use lighttable_core::terms::{Limits, Terms};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::DONE;
use crate::{
    AppState,
    actions::{self, Found},
    config::SignIn,
    error::{ApiResult, Body, Failures, Params},
    identity::{Authenticator, Caller},
};

#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SignInMethod {
    /// Microsoft Entra ID; the scope of the API is `api://<client_id>/access`.
    Entra {
        tenant_id: String,
        client_id: String,
    },
    /// Development: everyone says who they are, with `Bearer dev:<id>`.
    Open { people: Vec<OpenPerson> },
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenPerson {
    pub id: String,
    pub name: String,
    pub is_admin: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SignInConfig {
    pub sign_in: SignInMethod,
    /// Whether local agents can connect over MCP.
    pub has_mcp: bool,
}

/// How people sign in.
#[utoipa::path(get, path = "/v1/sign-in", security(()), responses((status = 200, body = SignInConfig), Failures))]
pub async fn sign_in_config(State(state): State<Arc<AppState>>) -> Json<SignInConfig> {
    let sign_in = match (&state.config.sign_in, &state.authenticator) {
        (
            SignIn::Entra {
                tenant_id,
                client_id,
            },
            _,
        ) => SignInMethod::Entra {
            tenant_id: tenant_id.clone(),
            client_id: client_id.clone(),
        },
        (SignIn::Open { .. }, Authenticator::Open(sample)) => SignInMethod::Open {
            people: sample
                .people
                .iter()
                .filter(|entry| !entry.person.is_guest)
                .map(|entry| OpenPerson {
                    id: entry.person.id.clone(),
                    name: entry.person.name.clone(),
                    is_admin: entry.is_admin,
                })
                .collect(),
        },
        (SignIn::Open { .. }, Authenticator::Entra(_)) => SignInMethod::Open { people: Vec::new() },
    };
    Json(SignInConfig {
        sign_in,
        has_mcp: crate::mcp::is_offered(&state.config),
    })
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    /// The Entra object ID, or the ID of a crew.
    pub id: String,
    pub name: String,
    pub is_admin: bool,
    pub limits: Limits,
}

#[utoipa::path(get, path = "/v1/me", responses((status = 200, body = Me), Failures))]
pub async fn me(State(state): State<Arc<AppState>>, caller: Caller) -> Json<Me> {
    Json(Me {
        id: caller.actor.holder.id().to_owned(),
        name: caller.actor.name,
        is_admin: caller.is_admin,
        limits: state.config.limits,
    })
}

/// How long things stay.
#[utoipa::path(get, path = "/v1/terms", responses((status = 200, body = Terms), Failures))]
pub async fn terms(State(state): State<Arc<AppState>>) -> ApiResult<Json<Terms>> {
    Ok(Json(state.db.terms().await?))
}

/// Changes how long things stay. It counts for what is created, shared, replaced or extended from now on.
#[utoipa::path(put, path = "/v1/admin/terms", request_body = Terms, responses((status = 204), Failures))]
pub async fn set_terms(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Body(terms): Body<Terms>,
) -> ApiResult<axum::http::StatusCode> {
    state.db.set_terms(&terms).await?;
    tracing::info!(target: "audit", action = "set_terms", id = caller.actor.holder.id(), ?terms);
    Ok(DONE)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Search {
    /// Part of a name or a mail address, at least two characters.
    pub q: String,
}

/// People and groups to share with.
#[utoipa::path(get, path = "/v1/directory", params(Search), responses((status = 200, body = Found), Failures))]
pub async fn find(
    State(state): State<Arc<AppState>>,
    Params(search): Params<Search>,
) -> ApiResult<Json<Found>> {
    actions::find(&state, &search.q).await.map(Json)
}
