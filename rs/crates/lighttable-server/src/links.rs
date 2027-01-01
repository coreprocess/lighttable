//! Links for programs, as `spec/links.md` describes them. Every use checks the right of whoever handed out the link.

use std::{sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::{Body, BodyDataStream, Bytes},
    extract::{
        DefaultBodyLimit, Path, State,
        rejection::{BytesRejection, PathRejection},
    },
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::{get, post, put},
};
use futures::StreamExt;
use lighttable_core::{Error, Timestamp, artifact::File, path, terms::Limits};
use lighttable_db::{
    links::{Direction, Link},
    sweep::UPLOAD_TIMEOUT,
    uploads::{Expected, Stored, digest_of},
};
use lighttable_store::PutError;
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    access::Opened,
    actions::{issuer, note},
    delivery::{Delivery, deliver},
    error::{ApiError, ApiResult, ErrorBody, ErrorKind, Ids},
};

const MAX_COMPLETE_BYTES: usize = 16 * 1024;
/// A file that was refused is still read for this long.
const REFUSED_PATIENCE: Duration = Duration::from_secs(30);

pub fn router() -> Router<Arc<AppState>> {
    let files = put(upload).delete(remove).get(download);
    Router::new()
        .route("/l/{token}/manifest.json", get(manifest))
        .route("/l/{token}/files/", put(nameless))
        .route(
            "/l/{token}/files/{*path}",
            files.layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/l/{token}/complete",
            post(complete).layer(DefaultBodyLimit::max(MAX_COMPLETE_BYTES)),
        )
        .method_not_allowed_fallback(wrong_method)
}

async fn wrong_method() -> (StatusCode, Json<ErrorBody>) {
    let message = "The link does not take this method here.";
    let body = ErrorBody::new(ErrorKind::InvalidRequestError, message);
    (StatusCode::METHOD_NOT_ALLOWED, Json(body))
}

/// A link in use, and what its issuer may do.
struct Used {
    link: Link,
    opened: Opened,
}

async fn used(state: &AppState, token: &str, direction: Option<Direction>) -> ApiResult<Used> {
    let unknown = || ApiError::from(Error::not_found("The link is unknown or has expired; it"));
    let link = state.db.link(token).await?.ok_or_else(unknown)?;
    let fits = direction.is_none_or(|direction| direction == link.direction);
    if !fits {
        return Err(ApiError::invalid(match link.direction {
            Direction::Read => "This link only reads. Ask for an upload link.",
            Direction::Upload => "This link only uploads. Ask for a read link.",
        }));
    }
    let opened = issuer(state, &link)
        .await
        .map_err(|error| match error.kind() {
            ErrorKind::PermissionError => ApiError::new(
                ErrorKind::PermissionError,
                "Whoever handed out this link has lost the right to the artifact.",
            ),
            ErrorKind::ExpiredError | ErrorKind::DeletedError | ErrorKind::NotFoundError => {
                unknown()
            }
            _ => error,
        })?;
    Ok(Used { link, opened })
}

#[derive(Serialize)]
struct Manifest {
    id: String,
    title: String,
    /// Of a read link: the version it reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_path: Option<String>,
    /// The end of the link.
    expires_at: Timestamp,
    files: Vec<File>,
    #[serde(flatten)]
    upload: Option<UploadManifest>,
}

/// What only the manifest of an upload link says.
#[derive(Serialize)]
struct UploadManifest {
    /// Whether the version began with the files of the one before.
    keep_files: bool,
    /// Stands for these files; `complete` compares it.
    digest: String,
    limits: Limits,
}

async fn manifest(
    State(state): State<Arc<AppState>>,
    Ids(token): Ids<String>,
) -> ApiResult<Json<Manifest>> {
    let Used { link, opened } = used(&state, &token, None).await?;
    let files = state.db.files_of_version(&link.version_id).await?;
    let is_read = link.direction == Direction::Read;
    let start = path::start_of(files.iter().map(|file| file.path.as_str()));
    let start_path = start.filter(|_| is_read).map(str::to_owned);
    if is_read {
        note("read", &link.artifact_id, &link.issuer);
    }
    let upload = (!is_read).then(|| UploadManifest {
        keep_files: link.keeps_files,
        digest: digest_of(&files),
        limits: state.config.limits,
    });
    Ok(Json(Manifest {
        title: opened.artifact.title,
        version: link.number.filter(|_| is_read),
        start_path,
        expires_at: link.expires_at,
        files,
        upload,
        id: link.artifact_id,
    }))
}

async fn download(
    State(state): State<Arc<AppState>>,
    Ids((token, path)): Ids<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let used = used(&state, &token, Some(Direction::Read)).await?;
    let found = state.db.stored_file(&used.link.version_id, &path).await?;
    let (file, blob_id) = found.ok_or_else(|| Error::not_found("The file"))?;
    note("download", &used.link.artifact_id, &used.link.issuer);
    let delivery = Delivery {
        file: &file,
        blob_id: &blob_id,
        is_download: true,
        is_plain: false,
    };
    Ok(deliver(&state, delivery, &headers))
}

async fn nameless(headers: HeaderMap, body: Body) -> ApiError {
    read_the_rest(&headers, &mut body.into_data_stream()).await;
    ApiError::invalid("The file has no name: PUT <link>/files/<path>.")
}

async fn upload(
    State(state): State<Arc<AppState>>,
    path: Result<Path<(String, String)>, PathRejection>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<(StatusCode, Json<File>)> {
    let mut body = body.into_data_stream();
    let answer = take(&state, path, &headers, &mut body).await;
    if answer.is_err() {
        read_the_rest(&headers, &mut body).await;
    }
    answer
}

/// Reads what is still coming of a file that was refused, and throws it away. Whoever is still sending when the
/// connection closes sees it break and never gets the answer; behind a proxy that becomes a `500`.
async fn read_the_rest(headers: &HeaderMap, body: &mut BodyDataStream) {
    // whoever waits for a go-ahead has sent nothing, and reading would ask for it
    if headers.contains_key(header::EXPECT) {
        return;
    }
    let rest = async { while let Some(Ok(_)) = body.next().await {} };
    if tokio::time::timeout(REFUSED_PATIENCE, rest).await.is_err() {
        tracing::debug!("a refused file was not read to its end");
    }
}

async fn take(
    state: &AppState,
    path: Result<Path<(String, String)>, PathRejection>,
    headers: &HeaderMap,
    body: &mut BodyDataStream,
) -> ApiResult<(StatusCode, Json<File>)> {
    let Path((token, path)) =
        path.map_err(|_| ApiError::invalid("The path of a file is percent-encoded UTF-8."))?;
    let Used { link, opened } = used(state, &token, Some(Direction::Upload)).await?;
    let limits = &state.config.limits;
    let too_large = || {
        ApiError::new(
            ErrorKind::TooLargeError,
            format!("A file has at most {} MB.", limits.file_bytes / 1_000_000),
        )
    };
    let announced = headers.get(header::CONTENT_LENGTH);
    let announced = announced.and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    if announced.is_some_and(|size| size > limits.file_bytes) {
        return Err(too_large());
    }
    let asking = opened.asking(&link.issuer);
    let size = announced.unwrap_or_default();
    // pieces of a file wait in memory, so not every upload can go on at once
    let uploads = &state.uploads;
    let turn = tokio::time::timeout(uploads.patience, uploads.turns.acquire()).await;
    let busy = || {
        let message = "Too many files are on their way at the moment. Send the file again soon.";
        ApiError::new(ErrorKind::UnavailableError, message)
    };
    let turn = turn.map_err(|_| busy())?.map_err(Error::internal)?;
    let blob_id = state
        .db
        .begin_file(asking, &link, &path, size, limits)
        .await?;
    let written = state.store.put(&blob_id, body, limits.file_bytes);
    let written = tokio::time::timeout(UPLOAD_TIMEOUT, written).await;
    drop(turn);
    let written = match written {
        Ok(Ok(written)) => written,
        failed => {
            state.db.abandon_file(&blob_id).await?;
            return Err(match failed {
                Ok(Err(PutError::TooLarge)) => too_large(),
                Ok(Err(PutError::Store(error))) => error.into(),
                _ => ApiError::new(
                    ErrorKind::UnavailableError,
                    "The upload was interrupted. Send the file again.",
                ),
            });
        }
    };
    let stored = Stored {
        blob_id,
        size: written.size,
        sha256: written.sha256,
    };
    // the right may have ended while the file was on its way
    let Used { link, opened } = match used(state, &token, Some(Direction::Upload)).await {
        Ok(used) => used,
        Err(error) => {
            state.db.abandon_file(&stored.blob_id).await?;
            return Err(error);
        }
    };
    let asking = opened.asking(&link.issuer);
    let file = state
        .db
        .finish_file(asking, &link, &path, &stored, limits)
        .await?;
    Ok((StatusCode::CREATED, Json(file)))
}

async fn remove(
    State(state): State<Arc<AppState>>,
    Ids((token, path)): Ids<(String, String)>,
) -> ApiResult<StatusCode> {
    let Used { link, opened } = used(&state, &token, Some(Direction::Upload)).await?;
    let asking = opened.asking(&link.issuer);
    state.db.remove_file(asking, &link, &path).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What the new version holds, as the program knows it.
#[derive(Debug, Default, Deserialize)]
struct Announced {
    files: Option<u32>,
    bytes: Option<u64>,
    digest: Option<String>,
}

#[derive(Serialize)]
struct Completed {
    id: String,
    title: String,
    version: u32,
    address: String,
    files: u32,
    bytes: u64,
}

async fn complete(
    State(state): State<Arc<AppState>>,
    Ids(token): Ids<String>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<Completed>> {
    let wrong =
        || ApiError::invalid("The body is JSON with 'files', 'bytes' and 'digest', or empty.");
    let body = body.map_err(|_| wrong())?;
    let announced: Announced = if body.is_empty() {
        Announced::default()
    } else {
        serde_json::from_slice(&body).map_err(|_| wrong())?
    };
    let Used { link, opened } = used(&state, &token, Some(Direction::Upload)).await?;
    let asking = opened.asking(&link.issuer);
    let expected = Expected {
        files: announced.files,
        bytes: announced.bytes,
        digest: announced.digest.as_deref(),
    };
    let done = state.db.complete(asking, &link, expected).await?;
    if done.is_new {
        note("replace", &link.artifact_id, &link.issuer);
    }
    Ok(Json(Completed {
        address: state.config.artifact_address(&link.artifact_id),
        id: link.artifact_id,
        title: done.title,
        version: done.number,
        files: done.content.files,
        bytes: done.content.bytes,
    }))
}
