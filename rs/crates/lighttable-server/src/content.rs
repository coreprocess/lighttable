//! The files of an artifact for a browser.
//!
//! An artifact can be a report with scripts, written by an agent that read anything. It is shown in a frame that has no
//! origin of its own: it cannot read Lighttable's pages, storage or cookies, or call the API in the person's name.
//! The policy sent with every file lets it load the files of this artifact and nothing else, so it can send nothing
//! anywhere. A page that somebody opens outside the frame is saved instead of shown.
//!
//! A frame like that sends no sign-in, so the addresses carry one: an encrypted token that names the person, the
//! artifact and the version. The person's right is checked for every file.

use std::{sync::Arc, time::Duration};

use async_zip::{Compression, ZipEntryBuilder, tokio::write::ZipFileWriter};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use futures::{AsyncWriteExt, StreamExt, TryStreamExt, stream};
use lighttable_core::{
    Error, Timestamp,
    access::{Actor, Person, Right},
    artifact::{File, Version},
};
use lighttable_store::StoreError;
use serde::{Deserialize, Serialize};
use tokio_util::io::ReaderStream;

use crate::{
    AppState, access,
    actions::note,
    delivery::{Delivery, attachment, deliver},
    error::{ApiError, ApiResult, Ids, Params},
    identity::Caller,
    routes::artifacts::Sight,
    sealed::Sealer,
};

const PURPOSE: &str = "content";
const KIND: &str = "view";
/// A page that stays open longer is opened again.
const LIFETIME: Duration = Duration::from_secs(8 * 60 * 60);
const HOOK_PATH: &str = "/content/hook.js";
const HOOK: &str = include_str!("hook.js");
/// The first bytes of a page, enough to find where its document type ends.
const HEAD: usize = 16 * 1024;
/// Browsers look for the encoding only in this part of them.
const CHARSET_HEAD: usize = 1024;
/// Between the task that packs an archive and the one that sends it.
const PIPE: usize = 256 * 1024;
const PDF: &str = "application/pdf";

/// What an address of a file stands for.
#[derive(Serialize, Deserialize)]
struct Ticket {
    artifact_id: String,
    version: u32,
    /// An old version when it was opened: then it is only for editors.
    is_old: bool,
    person: Person,
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(HOOK_PATH, get(hook))
        .route("/content/{token}/files/{*path}", get(file))
        .route("/content/{token}/all.zip", get(archive))
}

/// Lets a person look at a version.
pub async fn open(
    state: &AppState,
    caller: &Caller,
    id: &str,
    version: Option<u32>,
) -> ApiResult<Sight> {
    let person = caller.person_id().filter(|_| !caller.is_service);
    let person = person.ok_or_else(|| ApiError::invalid("Only people look at artifacts."))?;
    let (version, is_old) = check(state, caller, id, version).await?;
    let ticket = Ticket {
        artifact_id: id.to_owned(),
        version: version.number,
        is_old,
        person: Person {
            id: person.to_owned(),
            name: caller.actor.name.clone(),
        },
    };
    let token = Sealer::new(&state.db, PURPOSE).seal(KIND, &ticket, Some(LIFETIME))?;
    note("view", id, &caller.actor);
    Ok(Sight {
        base: format!("/content/{token}/"),
        expires_at: Timestamp::now() + LIFETIME,
        files: state.db.files(id, version.number).await?,
        version,
    })
}

/// The version, if the person may see it, and whether it is an old one: those are for editors.
async fn check(
    state: &AppState,
    caller: &Caller,
    id: &str,
    number: Option<u32>,
) -> ApiResult<(Version, bool)> {
    let opened = access::open(state, caller, id, Right::Read).await?;
    let current = opened.artifact.current;
    let Some(number) = number else {
        let nothing = || Error::conflict("Nothing was uploaded to this artifact yet.");
        return Ok((current.ok_or_else(nothing)?, false));
    };
    if let Some(current) = current.filter(|current| current.number == number) {
        return Ok((current, false));
    }
    if opened.right < Right::Edit {
        return Err(access::no_access());
    }
    let versions = state.db.versions(id).await?;
    let version = versions
        .into_iter()
        .find(|version| version.number == number);
    let version = version.ok_or_else(|| Error::not_found(format!("Version {number}")))?;
    Ok((version, true))
}

/// What a token stands for, if the person still has the right. A page that was opened before the artifact was
/// replaced goes on showing the version it began with.
async fn admitted(state: &AppState, token: &str) -> ApiResult<(Ticket, Caller, String)> {
    let ticket: Option<Ticket> = Sealer::new(&state.db, PURPOSE).open(KIND, token);
    let ticket = ticket.ok_or_else(|| Error::not_found("The file"))?;
    let caller = Caller {
        // whether they still belong to the organisation is asked, too
        is_member: false,
        ..Caller::signed_in(Actor::person(ticket.person.clone()), false)
    };
    let needed = if ticket.is_old {
        Right::Edit
    } else {
        Right::Read
    };
    access::admit(state, &caller, &ticket.artifact_id, needed).await?;
    let version = state
        .db
        .version_id(&ticket.artifact_id, ticket.version)
        .await?;
    let version = version.ok_or_else(|| Error::not_found("The version"))?;
    Ok((ticket, caller, version))
}

/// What a browser may do with a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Save,
    /// It fills the frame, and no script in it runs.
    Look,
    /// A page that runs scripts, or something such a page loads.
    Run,
}

/// The policy for the files behind this token.
fn policy(state: &AppState, token: &str, media_type: &str, purpose: Use) -> HeaderValue {
    // some browsers show what they should save when a sandbox forbids to save it; then at least nothing in it runs
    if purpose == Use::Save {
        return HeaderValue::from_static("sandbox; default-src 'none'; frame-ancestors 'none'");
    }
    // browsers show a PDF with a viewer of their own, which does not start in a sandbox; it runs no page scripts
    if media_type == PDF {
        return HeaderValue::from_static("default-src 'none'; frame-ancestors 'self'");
    }
    let origin = state.config.origin();
    let files = format!("{origin}/content/{token}/files/");
    let scripts = match purpose {
        Use::Run => format!("{files} {origin}{HOOK_PATH} 'unsafe-inline' 'unsafe-eval' blob:"),
        _ => "'none'".to_owned(),
    };
    let policy = format!(
        "sandbox allow-scripts; default-src 'none'; script-src {scripts}; \
         worker-src {files} blob:; style-src {files} 'unsafe-inline'; img-src {files} data: blob:; \
         font-src {files} data:; media-src {files} data: blob:; connect-src {files} data: blob:; \
         form-action 'none'; base-uri 'none'; frame-ancestors 'self'"
    );
    HeaderValue::from_str(&policy).expect("an address and a token are plain ASCII")
}

async fn hook() -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
        (header::CACHE_CONTROL, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
    ];
    (headers, HOOK).into_response()
}

#[derive(Deserialize)]
struct FileQuery {
    /// Present, whatever its value, when the file is to be saved.
    download: Option<String>,
}

async fn file(
    State(state): State<Arc<AppState>>,
    Ids((token, path)): Ids<(String, String)>,
    Params(query): Params<FileQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (ticket, caller, version_id) = admitted(&state, &token).await?;
    let found = state.db.stored_file(&version_id, &path).await?;
    let (file, blob_id) = found.ok_or_else(|| Error::not_found("The file"))?;
    let is_download = query.download.is_some()
        || !is_shown(&file.media_type)
        || (is_alone(&headers) && file.media_type != PDF);
    if query.download.is_some() {
        note("download", &ticket.artifact_id, &caller.actor);
    }
    let fills_frame = fills_frame(&headers);
    let is_page = file.media_type == "text/html" && !is_download;
    let (mut response, purpose) = if is_page {
        page(&state, &file, &blob_id).await?
    } else {
        let delivery = Delivery {
            file: &file,
            blob_id: &blob_id,
            is_download,
            is_plain: fills_frame && file.media_type.starts_with("text/"),
        };
        let purpose = match (is_download, fills_frame) {
            (true, _) => Use::Save,
            (false, true) => Use::Look,
            (false, false) => Use::Run,
        };
        (deliver(&state, delivery, &headers), purpose)
    };
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        policy(&state, &token, &file.media_type, purpose),
    );
    headers.insert(header::VARY, HeaderValue::from_static("sec-fetch-dest"));
    // the frame has no origin, so its scripts load the artifact's own files as a stranger; the token is what admits
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::X_DNS_PREFETCH_CONTROL,
        HeaderValue::from_static("off"),
    );
    Ok(response)
}

/// Whether the file fills a tab of its own, or may do so: browsers from before 2023 do not say. There a page could lead
/// the browser anywhere, with what it read in the address; Lighttable's own frame does not let it.
fn is_alone(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-dest")
        .is_none_or(|target| target == "document")
}

/// Whether the file is shown by itself, not loaded by a page. Then text of any kind is just text: browsers would save
/// a table instead of showing it, and run what stands in XML.
fn fills_frame(headers: &HeaderMap) -> bool {
    let target = headers.get("sec-fetch-dest");
    target.is_some_and(|target| {
        ["document", "iframe", "frame", "embed", "object"]
            .iter()
            .any(|frame| target == frame)
    })
}

/// Whether a browser can show it, or a page may need it.
fn is_shown(media_type: &str) -> bool {
    let (kind, _) = media_type.split_once('/').unwrap_or_default();
    ["text", "image", "audio", "video", "font"].contains(&kind)
        || [
            PDF,
            "application/json",
            "application/javascript",
            "application/wasm",
            "application/manifest+json",
        ]
        .contains(&media_type)
}

/// An HTML page with the hook as its first script. A page that has no place for it runs no scripts.
async fn page(state: &AppState, file: &File, blob_id: &str) -> ApiResult<(Response, Use)> {
    let head_end = file.size.min(HEAD as u64);
    let head: Vec<Bytes> = state.store.read(blob_id, 0..head_end).try_collect().await?;
    let mut head = head.concat();
    let charset = if names_charset(&head) {
        "text/html"
    } else {
        "text/html; charset=utf-8"
    };
    let mut size = file.size;
    let mut purpose = Use::Look;
    if let Some(at) = first_place(&head) {
        purpose = Use::Run;
        let script = format!("<script src=\"{HOOK_PATH}\"></script>");
        size += script.len() as u64;
        head.splice(at..at, script.into_bytes());
    }
    let rest = state.store.read(blob_id, head_end..file.size);
    let body = stream::once(async { Ok::<_, StoreError>(Bytes::from(head)) }).chain(rest);
    let headers = [
        (header::CONTENT_TYPE, charset),
        (header::CACHE_CONTROL, "private, no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    let mut response = (StatusCode::OK, headers, Body::from_stream(body)).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_LENGTH, size.into());
    Ok((response, purpose))
}

/// Whether the page itself says how its text is encoded, where browsers look for it.
fn names_charset(head: &[u8]) -> bool {
    let has_mark = [&[0xEF, 0xBB, 0xBF][..], &[0xFE, 0xFF], &[0xFF, 0xFE]]
        .iter()
        .any(|mark| head.starts_with(mark));
    has_mark
        || String::from_utf8_lossy(&head[..head.len().min(CHARSET_HEAD)])
            .to_ascii_lowercase()
            .contains("charset")
}

/// Where the first script goes: behind the document type, which has to come first, and what may stand before it:
/// comments, and the first line of XML. Nothing for text of two bytes per character, where plain ASCII would only do
/// harm.
fn first_place(head: &[u8]) -> Option<usize> {
    if head.starts_with(&[0xFE, 0xFF]) || head.starts_with(&[0xFF, 0xFE]) {
        return None;
    }
    let mut at = if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let start = at;
    loop {
        at += head[at..]
            .iter()
            .take_while(|byte| byte.is_ascii_whitespace())
            .count();
        let rest = &head[at..];
        let end = if rest.starts_with(b"<!--") {
            // `<!-->` is a whole comment, `<!--!>` only the start of one
            let ends = [(2, &b"-->"[..]), (4, b"--!>")].map(|(from, mark)| {
                let mut places = rest[from..].windows(mark.len());
                let found = places.position(|end| end == mark);
                found.map(|at| from + at + mark.len())
            });
            ends.into_iter().flatten().min()
        } else if rest.starts_with(b"<?") {
            rest.iter()
                .position(|byte| *byte == b'>')
                .map(|end| end + 1)
        } else if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<!doctype") {
            let end = rest.iter().position(|byte| *byte == b'>')?;
            return Some(at + end + 1);
        } else {
            // no document type: then the script may come first
            return Some(start);
        };
        // a comment that is longer than what was read
        at += end?;
    }
}

/// All files of the version in one archive, packed while it is sent.
async fn archive(
    State(state): State<Arc<AppState>>,
    Ids(token): Ids<String>,
) -> ApiResult<Response> {
    let (ticket, caller, version_id) = admitted(&state, &token).await?;
    let files = state.db.files_of_version(&version_id).await?;
    let title = state.db.artifact(&ticket.artifact_id).await?.title;
    note("download", &ticket.artifact_id, &caller.actor);
    let (reader, writer) = tokio::io::duplex(PIPE);
    let packed = tokio::spawn(async move {
        let packed = pack(&state, &version_id, files, writer).await;
        packed.map_err(|error| {
            tracing::warn!(%error, artifact = ticket.artifact_id, "an archive was not finished");
            std::io::Error::other("the archive was not finished")
        })
    });
    // a failure breaks the answer off; otherwise the browser would take the part for the whole
    let outcome = stream::once(async { packed.await.map_err(std::io::Error::other)? })
        .try_filter_map(async |()| Ok(None::<Bytes>));
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/zip"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (
            header::CONTENT_DISPOSITION,
            attachment(&format!("{}.zip", title.replace(['/', '\\'], "-"))),
        ),
    ];
    Ok((
        headers,
        Body::from_stream(ReaderStream::new(reader).chain(outcome)),
    )
        .into_response())
}

type Failure = Box<dyn std::error::Error + Send + Sync>;

async fn pack(
    state: &AppState,
    version_id: &str,
    files: Vec<File>,
    writer: tokio::io::DuplexStream,
) -> Result<(), Failure> {
    let mut archive = ZipFileWriter::with_tokio(writer);
    for file in files {
        let Some((_, blob_id)) = state.db.stored_file(version_id, &file.path).await? else {
            return Err("a file was deleted meanwhile".into());
        };
        let entry = ZipEntryBuilder::new(file.path.into(), Compression::Deflate);
        let mut entry = archive.write_entry_stream(entry).await?;
        let mut parts = state.store.read(&blob_id, 0..file.size);
        while let Some(part) = parts.try_next().await? {
            entry.write_all(&part).await?;
        }
        entry.close().await?;
    }
    archive.close().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(page: &str) -> String {
        let at = first_place(page.as_bytes()).expect("a place");
        format!("{}|{}", &page[..at], &page[at..])
    }

    #[test]
    fn the_hook_comes_first_behind_the_document_type() {
        assert_eq!(placed("<!DOCTYPE html><html>"), "<!DOCTYPE html>|<html>");
        assert_eq!(
            placed("\n<!-- a > b --> <!doctype html>x"),
            "\n<!-- a > b --> <!doctype html>|x"
        );
        assert_eq!(placed("<p>Hello"), "|<p>Hello");
        assert_eq!(placed("<!-- a --><p>"), "|<!-- a --><p>");
        assert_eq!(
            placed("\u{feff}<!doctype html>"),
            "\u{feff}<!doctype html>|"
        );
        assert_eq!(placed("\u{feff}<p>"), "\u{feff}|<p>");
        assert_eq!(placed(""), "|");
        assert_eq!(
            placed("<?xml version=\"1.0\"?><!DOCTYPE html>x"),
            "<?xml version=\"1.0\"?><!DOCTYPE html>|x"
        );
        assert_eq!(
            placed("<!-- a --!><script></script>--><!DOCTYPE html>"),
            "|<!-- a --!><script></script>--><!DOCTYPE html>",
            "browsers end the comment there"
        );
        for start in ["<!--!>", "<!---!>"] {
            let page = format!("{start}<!DOCTYPE html><p> --><script></script>");
            assert_eq!(placed(&page), format!("|{page}"), "still in the comment");
        }
        for comment in ["<!-->", "<!--->", "<!----!>"] {
            let page = format!("{comment}<!DOCTYPE html>x");
            assert_eq!(placed(&page), format!("{comment}<!DOCTYPE html>|x"));
        }
        assert_eq!(first_place(&[0xFF, 0xFE, b'<', 0]), None);
        assert_eq!(first_place(b"<!-- never ends"), None);
    }

    #[test]
    fn a_page_may_name_its_encoding() {
        assert!(names_charset(b"<meta CHARSET=iso-8859-1>"));
        assert!(names_charset("\u{feff}<p>".as_bytes()));
        assert!(!names_charset("<p>für".as_bytes()));
    }
}
