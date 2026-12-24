//! The HTTP side of Lighttable: the API, the links for programs, the files for browsers, the MCP server and the web
//! app.
//!
//! Every handler of the API carries a `#[utoipa::path]` description and is registered through `utoipa_axum`, so a
//! route cannot exist without its entry in `spec/openapi.json`. The groups in `routes` say who may call a route;
//! `access` decides what somebody may do with an artifact.

use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{MatchedPath, Request},
    middleware::from_fn_with_state,
};
use lighttable_core::directory::Directory;
use lighttable_db::Db;
use lighttable_store::Store;
use tokio::sync::Semaphore;
use tower_http::trace::{DefaultOnResponse, TraceLayer};
use tracing::Level;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::{router::OpenApiRouter, routes};

pub mod access;
mod actions;
pub mod config;
mod content;
mod delivery;
pub mod error;
mod health;
pub mod identity;
mod links;
mod mcp;
mod routes;
mod sealed;
pub mod serve;
mod shape;
mod web;
pub mod worker;

use config::Config;
use identity::{Authenticator, require_admin, require_caller, require_service};

/// Uploads one pod takes at the same time: each keeps a few pieces of a file in memory.
pub struct Uploads {
    pub turns: Semaphore,
    /// How long one waits for its turn before the program is asked to come back.
    pub patience: Duration,
}

impl Default for Uploads {
    fn default() -> Self {
        Self {
            turns: Semaphore::new(16),
            patience: Duration::from_secs(20),
        }
    }
}

/// What every handler can reach.
pub struct AppState {
    pub config: Config,
    pub db: Db,
    pub store: Store,
    pub directory: Arc<dyn Directory>,
    pub authenticator: Authenticator,
    pub uploads: Uploads,
}

type ApiRouter = OpenApiRouter<Arc<AppState>>;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Lighttable",
        description = "Files and folders with a title, an address, an end and rights. Every answer that is not a \
            success carries an `ErrorBody`. A service with the app role `Lighttable.Service` says in the header \
            `lighttable-acting` for whom it acts: percent-encoded JSON, `{\"person\": {\"id\", \"name\"}}` or \
            `{\"crew\": {\"id\", \"name\", \"started_by\"?: {\"id\", \"name\"}}}`.",
        version = "1"
    ),
    components(schemas(error::ErrorBody, error::ErrorDetail, error::ErrorKind)),
    security(("entra" = [])),
    modifiers(&BearerToken)
)]
struct ApiDoc;

struct BearerToken;

impl Modify for BearerToken {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        openapi.info.license = None;
        let components = openapi.components.get_or_insert_with(Default::default);
        let scheme = HttpBuilder::new()
            .scheme(HttpAuthScheme::Bearer)
            .bearer_format("JWT")
            .description(Some("An access token of Microsoft Entra ID for this app"))
            .build();
        components.add_security_scheme("entra", SecurityScheme::Http(scheme));
    }
}

fn describe(groups: [ApiRouter; 3]) -> (Router<Arc<AppState>>, utoipa::openapi::OpenApi) {
    let mut router = OpenApiRouter::with_openapi(ApiDoc::openapi()).merge(routes::for_everyone());
    for group in groups {
        router = router.merge(group);
    }
    router.split_for_parts()
}

/// The API's description as it is checked in: pretty-printed JSON with a final newline.
pub fn openapi_json() -> String {
    let (_, document) = describe([
        routes::for_callers(),
        routes::for_admins(),
        routes::for_services(),
    ]);
    let mut json = document.to_pretty_json().expect("the description is JSON");
    json.push('\n');
    json
}

/// The whole application.
pub fn app(state: Arc<AppState>) -> Router {
    let callers = from_fn_with_state(state.clone(), require_caller);
    let admins = from_fn_with_state(state.clone(), require_admin);
    // a pass names who gives it: the service says for whom it acts
    let services = OpenApiRouter::new()
        .routes(routes!(routes::services::pass))
        .route_layer(callers.clone())
        .routes(routes!(routes::services::forget))
        .route_layer(from_fn_with_state(state.clone(), require_service));
    let (api, _) = describe([
        routes::for_callers().route_layer(callers),
        routes::for_admins().route_layer(admins),
        services,
    ]);
    api.merge(links::router())
        .merge(content::router())
        .merge(mcp::router(&state))
        .merge(health::router())
        .with_state(state.clone())
        .fallback_service(web::app(&state.config))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(request_span)
                .on_response(DefaultOnResponse::new().level(Level::DEBUG)),
        )
}

/// The method and the route as declared: an address as sent can carry codes and tokens.
fn request_span(request: &Request) -> tracing::Span {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("(web app)", MatchedPath::as_str);
    tracing::info_span!("request", method = %request.method(), route)
}
