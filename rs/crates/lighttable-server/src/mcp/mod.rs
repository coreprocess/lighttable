//! Lighttable as an MCP server: a person's local agent works with artifacts in the person's name.
//!
//! Every request stands for itself, so any pod answers it. People sign in through `oauth`; what their agent may do is
//! what they may do, except that an admin's agent is no admin.

mod oauth;
mod protocol;
mod tools;

use std::sync::Arc;

use axum::{
    Router,
    body::Bytes,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::post,
};
use lighttable_core::access::Actor;

use crate::{
    AppState,
    config::Config,
    error::{ApiError, ApiResult, ErrorKind},
    identity::{Caller, Identity, bearer},
};

const PATH: &str = "/mcp";

/// Without the cluster's token Lighttable could not sign people in for their clients.
pub fn is_offered(config: &Config) -> bool {
    config.is_open() || config.federated_token_file.is_some()
}

pub fn router(state: &Arc<AppState>) -> Router<Arc<AppState>> {
    if !is_offered(&state.config) {
        return Router::new();
    }
    let server = post(answer).layer(from_fn_with_state(state.clone(), let_in));
    let router = Router::new().route(PATH, server);
    if state.config.is_open() {
        router
    } else {
        router.merge(oauth::router())
    }
}

async fn answer(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    protocol::answer(&state, &caller, &headers, &body).await
}

/// Lets requests pass that come from a program somebody signed in for.
async fn let_in(State(state): State<Arc<AppState>>, mut request: Request, next: Next) -> Response {
    if !is_own_origin(request.headers(), &state.config.origin()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match identify(&state, request.headers()).await {
        Ok(Some(caller)) => {
            request.extensions_mut().insert(caller);
            next.run(request).await
        }
        Ok(None) => sign_in_first(&state, request.headers()),
        Err(error) => error.into_response(),
    }
}

/// Browsers name the page a request comes from. No page but Lighttable's own has business here: a foreign one
/// could reach a server on this machine that nobody has to sign in to.
fn is_own_origin(headers: &HeaderMap, own: &str) -> bool {
    headers
        .get(header::ORIGIN)
        .is_none_or(|origin| origin.as_bytes() == own.as_bytes())
}

async fn identify(state: &AppState, headers: &HeaderMap) -> ApiResult<Option<Caller>> {
    let person = if state.config.is_open() {
        match state.authenticator.identify(headers).await? {
            Identity::Person { person, .. } => Some(person),
            Identity::Service => None,
        }
    } else {
        match bearer(headers) {
            Some(token) => state.db.mcp_person(token).await?,
            None => None,
        }
    };
    // also for admins: a local agent needs no more than a person's rights
    Ok(person.map(|person| Caller::signed_in(Actor::person(person), false)))
}

/// Tells the client where to sign in.
fn sign_in_first(state: &AppState, headers: &HeaderMap) -> Response {
    let metadata = state.config.address(oauth::RESOURCE_METADATA);
    let error = match bearer(headers) {
        Some(_) => r#"error="invalid_token", "#,
        None => "",
    };
    let challenge = format!(
        r#"Bearer {error}scope="{}", resource_metadata="{metadata}""#,
        oauth::SCOPE
    );
    let mut response =
        ApiError::new(ErrorKind::AuthenticationError, "Sign in first.").into_response();
    let challenge = HeaderValue::from_str(&challenge).expect("an address is plain ASCII");
    response
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, challenge);
    response
}
