//! Sending a stored file, whole or in part.

use std::ops::Range;

use axum::{
    Json,
    body::Body,
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use lighttable_core::artifact::File;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use crate::{
    AppState,
    error::{ErrorBody, ErrorKind},
};

/// What may stand unencoded in a file name of `Content-Disposition` (RFC 8187).
const FILE_NAME: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
/// The bytes were checked against the hash when they were written, and an object never changes. Whether somebody may
/// have them is asked every time.
const CACHING: &str = "private, no-cache";

pub struct Delivery<'a> {
    pub file: &'a File,
    pub blob_id: &'a str,
    /// Whether a browser saves it instead of showing it.
    pub is_download: bool,
    /// Whether it is shown as text, whatever kind of text it is.
    pub is_plain: bool,
}

fn header_value(text: &str) -> HeaderValue {
    HeaderValue::from_str(text).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The name the browser saves a file under.
pub fn attachment(path: &str) -> HeaderValue {
    let name = path.rsplit('/').next().unwrap_or(path);
    let name = utf8_percent_encode(name, FILE_NAME);
    header_value(&format!("attachment; filename*=UTF-8''{name}"))
}

/// Text is UTF-8 unless the file says otherwise, which only HTML can.
fn content_type(media_type: &str) -> HeaderValue {
    let is_text = media_type.starts_with("text/") || media_type == "application/json";
    if is_text && media_type != "text/html" {
        return header_value(&format!("{media_type}; charset=utf-8"));
    }
    header_value(media_type)
}

/// The one range a request asks for: nothing when it asks for none or in a way that is not supported, an error when
/// the file has no such part.
fn range(headers: &HeaderMap, size: u64) -> Result<Option<Range<u64>>, ()> {
    let value = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes="));
    let Some((first, last)) = value.and_then(|value| value.trim().split_once('-')) else {
        return Ok(None);
    };
    let (first, last) = (first.trim(), last.trim());
    if last.contains(',') {
        return Ok(None);
    }
    let range = if first.is_empty() {
        let Ok(count) = last.parse::<u64>() else {
            return Ok(None);
        };
        size.saturating_sub(count)..size
    } else {
        let Ok(first) = first.parse::<u64>() else {
            return Ok(None);
        };
        let end = match last {
            "" => size,
            last => match last.parse::<u64>() {
                Ok(last) if last >= first => size.min(last.saturating_add(1)),
                _ => return Ok(None),
            },
        };
        first..end
    };
    if range.start >= range.end {
        return Err(());
    }
    Ok(Some(range))
}

pub fn deliver(state: &AppState, delivery: Delivery<'_>, headers: &HeaderMap) -> Response {
    let Delivery {
        file,
        blob_id,
        is_download,
        is_plain,
    } = delivery;
    let tag = header_value(&format!("\"{}\"", file.sha256));
    let is_known = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|known| *known == tag);
    let mut common = vec![
        (header::ETAG, tag),
        (header::CACHE_CONTROL, HeaderValue::from_static(CACHING)),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ),
    ];
    if is_known {
        return with(StatusCode::NOT_MODIFIED, common, Body::empty());
    }
    let media_type = if is_plain {
        "text/plain"
    } else {
        file.media_type.as_str()
    };
    common.extend([
        (header::CONTENT_TYPE, content_type(media_type)),
        (header::ACCEPT_RANGES, HeaderValue::from_static("bytes")),
    ]);
    if is_download {
        common.push((header::CONTENT_DISPOSITION, attachment(&file.path)));
    }
    let (status, part) = match range(headers, file.size) {
        Ok(None) => (StatusCode::OK, 0..file.size),
        Ok(Some(part)) => {
            let content_range = format!("bytes {}-{}/{}", part.start, part.end - 1, file.size);
            common.push((header::CONTENT_RANGE, header_value(&content_range)));
            (StatusCode::PARTIAL_CONTENT, part)
        }
        Err(()) => {
            let content_range = header_value(&format!("bytes */{}", file.size));
            let message = format!(
                "The file has {} bytes, none of them in this range.",
                file.size
            );
            let refusal = ErrorBody::new(ErrorKind::InvalidRequestError, message);
            let status = StatusCode::RANGE_NOT_SATISFIABLE;
            let headers = [(header::CONTENT_RANGE, content_range)];
            return (status, headers, Json(refusal)).into_response();
        }
    };
    common.push((header::CONTENT_LENGTH, (part.end - part.start).into()));
    let body = Body::from_stream(state.store.read(blob_id, part));
    with(status, common, body)
}

fn with(status: StatusCode, headers: Vec<(HeaderName, HeaderValue)>, body: Body) -> Response {
    let mut response = (status, body).into_response();
    response.headers_mut().extend(headers);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_range_is_understood() {
        let read = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, value.parse().expect("a header"));
            range(&headers, 100)
        };
        assert_eq!(read("bytes=0-9"), Ok(Some(0..10)));
        assert_eq!(read("bytes=90-"), Ok(Some(90..100)));
        assert_eq!(read("bytes=90-500"), Ok(Some(90..100)));
        assert_eq!(read("bytes=-10"), Ok(Some(90..100)));
        assert_eq!(read("bytes=-500"), Ok(Some(0..100)));
        assert_eq!(read("bytes=100-"), Err(()));
        assert_eq!(read("bytes=-0"), Err(()));
        for ignored in [
            "bytes=0-1,5-6",
            "lines=0-1",
            "bytes=x-1",
            "bytes=9-1",
            "bytes=-",
        ] {
            assert_eq!(read(ignored), Ok(None), "{ignored}");
        }
        assert_eq!(range(&HeaderMap::new(), 100), Ok(None));
    }

    #[test]
    fn names_are_encoded() {
        let name = attachment("a/Übersicht \"1\".pdf");
        assert_eq!(
            name,
            "attachment; filename*=UTF-8''%C3%9Cbersicht%20%221%22.pdf"
        );
    }
}
