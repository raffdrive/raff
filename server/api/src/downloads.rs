//! The bytes of a file. Always as a download: a file from somebody else never runs as a page of
//! Raff.

use axkit::axum::body::Body;
use axkit::axum::http::{HeaderMap, HeaderName, HeaderValue, header};
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use http_range_header::parse_range_header;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use raff_core::disk::{Disk, hex};
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use serde::Deserialize;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::scanning::Scanning;
use crate::trash::KeepDays;

/// These are read from the disk and sent at once.
const PIECE: usize = 128 * 1024;
/// Only what a browser shows or plays by itself. Never a page or a script: they would be a part of
/// Raff.
const SHOWN: [&str; 4] = ["image", "video", "audio", "application/pdf"];
/// In the name of a download, everything else is written as `%20`.
const PLAIN: AsciiSet = NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// What it is, going by the ending of its name.
pub fn kind(name: &str) -> String {
    let guess = mime_guess::from_path(name).first();
    let guess =
        guess.filter(|kind| SHOWN.iter().any(|shown| kind.essence_str().starts_with(shown)));
    guess.map_or_else(|| "application/octet-stream".into(), |kind| kind.to_string())
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Which {
    /// An older version.
    pub version: Option<Uuid>,
}

/// Downloads a file. With the `Range` header only a part of it, so a download that broke off goes on
/// where it stopped.
#[get(
    "/api/files/{id}/content",
    responses(
        (status = 200, content_type = "*/*", body = Vec<u8>),
        (status = 206, content_type = "*/*", body = Vec<u8>),
        (status = 304, description = "Nothing changed since the last time"),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn download(
    State(db): State<Db>,
    State(disk): State<Disk>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(which): Query<Which>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let file = need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, me.session.person, id, which.version, days).await?;
    let content = content.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    send(&disk, &file.name, &content, &headers).await
}

/// The browser saves it under this name, and never shows it as a page.
pub fn attachment(name: &str) -> [(HeaderName, String); 4] {
    let name = utf8_percent_encode(name, &PLAIN);
    [
        (header::CACHE_CONTROL, "private, no-cache".into()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{name}")),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        (header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'".into()),
    ]
}

/// The answer with these bytes, or with the part of them that the headers ask for.
pub async fn send(
    disk: &Disk,
    name: &str,
    content: &Stored,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let bytes = content.bytes.cast_unsigned();
    let etag = format!("\"{}\"", hex(&content.hash));
    let kind = kind(name);
    let shared =
        ([(header::ETAG, etag.clone()), (header::ACCEPT_RANGES, "bytes".into())], attachment(name));
    let asked = |name: HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    if asked(header::IF_NONE_MATCH).is_some_and(|known| known.contains(&etag)) {
        return Ok((StatusCode::NOT_MODIFIED, shared).into_response());
    }

    // A part only makes sense if the rest came from the same version.
    let is_same = asked(header::IF_RANGE).is_none_or(|known| known == etag);
    let range = asked(header::RANGE).filter(|_| is_same);
    let part = match range.and_then(|range| parse_range_header(range).ok()) {
        None => None,
        Some(ranges) => match ranges.validate(bytes).as_deref() {
            Ok([part]) => Some(part.clone()),
            Ok(_) => None, // several parts at once: all of it is an answer too
            Err(_) => {
                let length = [(header::CONTENT_RANGE, format!("bytes */{bytes}"))];
                let text = "The file is not that long.";
                let error = ApiError::new(StatusCode::RANGE_NOT_SATISFIABLE, text);
                return Ok((length, error).into_response());
            }
        },
    };
    let (from, length) = match &part {
        Some(part) => (*part.start(), part.end() - part.start() + 1),
        None => (0, bytes),
    };
    let position = content.position.cast_unsigned() + from;
    let read = disk.read(&content.path, position, length).await?;
    let body = Body::from_stream(ReaderStream::with_capacity(read, PIECE));
    let kind = [(header::CONTENT_TYPE, kind)];
    let mut answer = (shared, kind, body).into_response();
    answer.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    if let Some(part) = part {
        *answer.status_mut() = StatusCode::PARTIAL_CONTENT;
        let place = format!("bytes {}-{}/{bytes}", part.start(), part.end());
        let place = HeaderValue::from_str(&place).map_err(ApiError::internal)?;
        answer.headers_mut().insert(header::CONTENT_RANGE, place);
    }
    Ok(answer)
}
