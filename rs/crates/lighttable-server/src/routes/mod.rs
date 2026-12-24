//! The routes of the API and who may use them.

pub mod admin;
pub mod artifacts;
pub mod services;
pub mod setup;

use axum::http::StatusCode;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::routes;

use crate::ApiRouter;

#[derive(Debug, Serialize, ToSchema)]
pub struct List<T: ToSchema> {
    pub data: Vec<T>,
}

const DONE: StatusCode = StatusCode::NO_CONTENT;

/// What a browser needs before anyone signed in.
pub fn for_everyone() -> ApiRouter {
    ApiRouter::new().routes(routes!(setup::sign_in_config))
}

/// For people, and for services that act for a person or a crew. Each handler goes through `actions`, which checks the
/// right to the artifact.
pub fn for_callers() -> ApiRouter {
    ApiRouter::new()
        .routes(routes!(setup::me))
        .routes(routes!(setup::terms))
        .routes(routes!(setup::find))
        .routes(routes!(artifacts::list, artifacts::create))
        .routes(routes!(
            artifacts::get,
            artifacts::rename,
            artifacts::delete
        ))
        .routes(routes!(artifacts::link))
        .routes(routes!(artifacts::view))
        .routes(routes!(artifacts::extend))
        .routes(routes!(artifacts::share, artifacts::unshare))
        .routes(routes!(artifacts::contacts))
        .routes(routes!(artifacts::versions))
        .routes(routes!(artifacts::restore))
        .routes(routes!(artifacts::delete_version))
        .routes(routes!(services::reach))
}

pub fn for_admins() -> ApiRouter {
    ApiRouter::new()
        .routes(routes!(setup::set_terms))
        .routes(routes!(admin::overview))
        .routes(routes!(admin::transfer))
        .routes(routes!(admin::delete_any))
}

/// For the service that runs agents.
pub fn for_services() -> ApiRouter {
    ApiRouter::new()
        .routes(routes!(services::pass))
        .routes(routes!(services::forget))
}
