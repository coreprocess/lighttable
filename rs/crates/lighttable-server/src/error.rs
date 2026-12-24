//! How a failed request is answered.

use axum::{
    Json,
    extract::{
        FromRequest, FromRequestParts, Path, Query, Request,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use lighttable_core::{Error, Timestamp, directory::DirectoryError};
use lighttable_store::StoreError;
use serde::Serialize;
use utoipa::ToSchema;

/// In seconds.
const RETRY_AFTER: &str = "5";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    InvalidRequestError,
    AuthenticationError,
    PermissionError,
    NotFoundError,
    ConflictError,
    /// The artifact has reached its end.
    ExpiredError,
    /// Somebody deleted the artifact.
    DeletedError,
    TooLargeError,
    /// Something this request needs cannot be reached now; worth another try.
    UnavailableError,
    ApiError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorDetail {
    #[serde(rename = "type")]
    pub kind: ErrorKind,
    /// What went wrong, for the person who sent the request.
    pub message: String,
    /// When the artifact expired or was deleted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
}

/// The body of every answer that is not a success.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

impl ErrorBody {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            error: ErrorDetail {
                kind,
                message: message.into(),
                ended_at: None,
            },
        }
    }
}

#[derive(Debug)]
pub struct ApiError {
    kind: ErrorKind,
    message: String,
    ended_at: Option<Timestamp>,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            ended_at: None,
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidRequestError, message)
    }

    pub const fn status(&self) -> StatusCode {
        match self.kind {
            ErrorKind::InvalidRequestError => StatusCode::BAD_REQUEST,
            ErrorKind::AuthenticationError => StatusCode::UNAUTHORIZED,
            ErrorKind::PermissionError => StatusCode::FORBIDDEN,
            ErrorKind::NotFoundError => StatusCode::NOT_FOUND,
            ErrorKind::ConflictError => StatusCode::CONFLICT,
            ErrorKind::ExpiredError | ErrorKind::DeletedError => StatusCode::GONE,
            ErrorKind::TooLargeError => StatusCode::PAYLOAD_TOO_LARGE,
            ErrorKind::UnavailableError => StatusCode::SERVICE_UNAVAILABLE,
            ErrorKind::ApiError => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl From<Error> for ApiError {
    fn from(error: Error) -> Self {
        let kind = match &error {
            Error::NotFound(_) => ErrorKind::NotFoundError,
            Error::Invalid(_) => ErrorKind::InvalidRequestError,
            Error::Conflict(_) => ErrorKind::ConflictError,
            Error::Forbidden(_) => ErrorKind::PermissionError,
            Error::TooLarge(_) => ErrorKind::TooLargeError,
            Error::Unavailable(_) => ErrorKind::UnavailableError,
            Error::Ended {
                ended_at,
                is_expired,
            } => {
                let kind = if *is_expired {
                    ErrorKind::ExpiredError
                } else {
                    ErrorKind::DeletedError
                };
                return Self {
                    ended_at: Some(*ended_at),
                    ..Self::new(kind, error.to_string())
                };
            }
            Error::Internal(cause) => {
                tracing::error!(error = %cause, "a request failed");
                return Self::new(ErrorKind::ApiError, "An internal error; the log says more.");
            }
        };
        Self::new(kind, error.to_string())
    }
}

impl From<DirectoryError> for ApiError {
    fn from(error: DirectoryError) -> Self {
        tracing::warn!(%error, "the directory was not asked");
        Self::new(
            ErrorKind::UnavailableError,
            "The directory of the organisation cannot be reached at the moment.",
        )
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        tracing::error!(%error, "the store failed");
        Self::new(
            ErrorKind::UnavailableError,
            "The files cannot be reached at the moment.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let body = ErrorBody {
            error: ErrorDetail {
                kind: self.kind,
                message: self.message,
                ended_at: self.ended_at,
            },
        };
        let mut response = (status, Json(body)).into_response();
        if status == StatusCode::SERVICE_UNAVAILABLE {
            let headers = response.headers_mut();
            headers.insert(header::RETRY_AFTER, HeaderValue::from_static(RETRY_AFTER));
        }
        response
    }
}

/// `axum::Json` for request bodies, with errors in the API's shape.
pub struct Body<T>(pub T);

impl<S, T> FromRequest<S> for Body<T>
where
    S: Send + Sync,
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> ApiResult<Self> {
        let Json(value) = Json::from_request(request, state)
            .await
            .map_err(|rejection| ApiError::invalid(rejection.body_text()))?;
        Ok(Self(value))
    }
}

/// `axum::extract::Query`, with errors in the API's shape.
pub struct Params<T>(pub T);

impl<S, T> FromRequestParts<S> for Params<T>
where
    S: Send + Sync,
    Query<T>: FromRequestParts<S, Rejection = QueryRejection>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let Query(value) = Query::from_request_parts(parts, state)
            .await
            .map_err(|rejection| ApiError::invalid(rejection.body_text()))?;
        Ok(Self(value))
    }
}

/// The IDs in the path; what cannot be read names nothing.
pub struct Ids<T>(pub T);

impl<S, T> FromRequestParts<S> for Ids<T>
where
    S: Send + Sync,
    Path<T>: FromRequestParts<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let Path(value) = Path::from_request_parts(parts, state)
            .await
            .map_err(|_| Error::not_found("the address"))?;
        Ok(Self(value))
    }
}

/// The failures every route can answer with, for the interface description.
#[derive(utoipa::IntoResponses)]
#[allow(dead_code)]
pub enum Failures {
    #[response(status = "4XX", description = "The request was refused")]
    Refused(#[to_schema] ErrorBody),
    #[response(status = "5XX", description = "The request failed")]
    Failed(#[to_schema] ErrorBody),
}
