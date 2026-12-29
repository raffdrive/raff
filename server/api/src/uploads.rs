//! Big files, one by one. After a broken connection, a restart or a week an upload goes on where it
//! stopped. This is the open protocol tus 1.0.0 (https://tus.io/protocols/resumable-upload), so
//! there are finished libraries for browsers and phones.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axkit::axum::Extension;
use axkit::axum::body::Body;
use axkit::axum::extract::FromRequestParts;
use axkit::axum::http::{HeaderMap, HeaderName, HeaderValue, header, request::Parts};
use axkit::axum::response::Response;
use axkit::prelude::*;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use futures_util::StreamExt;
use raff_core::disk::{Content, Disk, Fingerprint, Writer};
use raff_db::access::Level;
use raff_db::saving::{self, IfExists};
use raff_db::uploads::{self, Upload};
use raff_db::{Db, drives};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::{OffsetDateTime, serde::rfc3339};
use tokio::sync::OwnedMutexGuard;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::bundles::way;
use crate::device::LoggedIn;
use crate::files::need_folder;
use crate::saving::{Arrived, New, disk_error, forget, must_fit, must_fit_on, save};

const VERSION: &str = "1.0.0";
const KIND: &str = "application/offset+octet-stream";
const RESUMABLE: HeaderName = HeaderName::from_static("tus-resumable");
const LENGTH: HeaderName = HeaderName::from_static("upload-length");
const OFFSET: HeaderName = HeaderName::from_static("upload-offset");
const METADATA: HeaderName = HeaderName::from_static("upload-metadata");
/// Not a part of tus: the ID of the file that the upload became.
const FILE: HeaderName = HeaderName::from_static("raff-file");

/// The disk confirms after so many bytes. If the power fails, at most these have to come again.
const CONFIRM_AFTER: u64 = 64 * 1024 * 1024;

/// Which uploads are getting bytes right now.
#[derive(Clone, Default)]
pub struct Running(Arc<Mutex<HashMap<Uuid, Slot>>>);

#[derive(Clone, Default)]
struct Slot {
    stop: CancellationToken,
    busy: Arc<tokio::sync::Mutex<()>>,
}

/// Nobody else touches this upload.
struct Turn {
    id: Uuid,
    running: Running,
    stop: CancellationToken,
    busy: OwnedMutexGuard<()>,
}

impl Running {
    /// Whoever comes last is right: when a phone changes from wifi to mobile, the server still waits
    /// for bytes on the old connection. That one stops, saves what it has, and makes room.
    async fn take(&self, id: Uuid, shutdown: &CancellationToken) -> ApiResult<Turn> {
        let stop = shutdown.child_token();
        let busy = {
            let mut slots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let slot = slots.entry(id).or_default();
            std::mem::replace(&mut slot.stop, stop.clone()).cancel();
            slot.busy.clone()
        };
        let busy = timeout(Duration::from_secs(20), busy.lock_owned()).await;
        let busy = busy.map_err(|_| ApiError::new(StatusCode::LOCKED, "The disk is too slow."))?;
        Ok(Turn { id, running: self.clone(), stop, busy })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut slots = self.running.0.lock().unwrap_or_else(PoisonError::into_inner);
        // One is in the list, and one is ours. If there are more, somebody is waiting in this place.
        if Arc::strong_count(OwnedMutexGuard::mutex(&self.busy)) == 2 {
            slots.remove(&self.id);
        }
    }
}

/// Everything an upload needs from the server.
struct Server {
    db: Db,
    disk: Disk,
    running: Running,
    shutdown: CancellationToken,
}

impl<S: Send + Sync> FromRequestParts<S> for Server {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let state = <(State<Db>, State<Disk>, State<Running>, Extension<CancellationToken>)>::from_request_parts(parts, state);
        let (State(db), State(disk), State(running), Extension(shutdown)) = state.await?;
        Ok(Self { db, disk, running, shutdown })
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Progress {
    bytes_here: i64,
    bytes_total: i64,
    /// The file it became. Only then it is saved. If all bytes are here and this is still empty, it
    /// was skipped, because another file has its name.
    file: Option<Uuid>,
}

/// What the header `Upload-Metadata` says.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct About {
    path: String,
    #[serde(default, with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
    #[serde(default)]
    if_exists: IfExists,
}

/// Begins the upload of a big file, and gives it an address. The first bytes can come with it.
#[post(
    "/api/folders/{id}/uploads",
    timeout = none,
    request_body(content = Vec<u8>, content_type = "application/offset+octet-stream"),
    params(
        ("id" = Uuid, Path),
        ("Tus-Resumable" = String, Header, description = "1.0.0"),
        ("Upload-Length" = i64, Header, description = "How many bytes it has"),
        ("Upload-Metadata" = String, Header, description = "Each with a space and its value in \
            Base64, with commas in between: path (such as `Trip/boat.mp4`), changedAt (when it was \
            changed on the device), ifExists (newVersion, keepBoth or skip)"),
    ),
    responses(
        (status = 201, headers(
            ("Location", description = "Where the bytes go"),
            ("Upload-Offset", description = "So many are saved already"),
        )),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn begin(
    server: Server,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<(StatusCode, HeaderMap)> {
    check_version(&headers)?;
    let bytes = number(&headers, LENGTH)?;
    let about = about(&headers).ok_or_else(|| ApiError::bad_request("Which file is it?"))?;
    way(&about.path).ok_or_else(|| ApiError::bad_request("No file can have this name."))?;
    let folder = need_folder(&server.db, &me, id, Level::Edit).await?;
    let new = uploads::New {
        path: about.path,
        changed_at: about.changed_at,
        if_exists: about.if_exists,
        bytes,
    };
    let mut tx = server.db.begin().await?;
    // One after the other, or several could each get the last room.
    drives::lock_room(&mut *tx, folder.drive).await?;
    must_fit(&mut *tx, &server.disk, folder.drive, bytes.cast_unsigned()).await?;
    let arriving = saving::begin(&mut *tx, "").await?;
    let id = uploads::add(&mut *tx, me.session.person, &folder, &arriving, &new).await?;
    tx.commit().await?;

    let mut upload = None;
    if bytes == 0 || headers.get(header::CONTENT_TYPE).is_some_and(|kind| kind == KIND) {
        upload = Some(server.first(me, id, body).await?);
    }
    let mut headers = answer(upload.as_ref());
    let place = HeaderValue::from_str(&format!("/api/uploads/{id}")).map_err(ApiError::internal)?;
    headers.insert(header::LOCATION, place);
    Ok((StatusCode::CREATED, headers))
}

/// Sends more bytes of it. If all are here, it becomes a file.
#[patch(
    "/api/uploads/{id}",
    timeout = none,
    request_body(content = Vec<u8>, content_type = "application/offset+octet-stream"),
    params(
        ("id" = Uuid, Path),
        ("Tus-Resumable" = String, Header, description = "1.0.0"),
        ("Upload-Offset" = i64, Header, description = "So many bytes came before these"),
    ),
    responses(
        (status = 204, headers(
            ("Upload-Offset", description = "So many bytes are saved now"),
            ("Raff-File", description = "The file it became, if all are here and it was not skipped"),
        )),
        (status = 409, body = ApiError, description = "Other bytes are needed. Ask how many are here"),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn send_more(
    server: Server,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<(StatusCode, HeaderMap)> {
    check_version(&headers)?;
    if headers.get(header::CONTENT_TYPE).is_none_or(|kind| kind != KIND) {
        let text = format!("The bytes have to come as {KIND}.");
        return Err(ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, text));
    }
    let offset = number(&headers, OFFSET)?;
    let upload = server.go_on(me, id, offset, body).await?;
    Ok((StatusCode::NO_CONTENT, answer(Some(&upload))))
}

/// How much of it is here? Whoever asks wants to go on, so an older connection that still sends
/// something stops. One that is finished is only there as long as its file is.
#[get("/api/uploads/{id}", ok = Progress)]
async fn progress(
    server: Server,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<(HeaderMap, Json<Progress>)> {
    let _turn = server.running.take(id, &server.shutdown).await?;
    let upload = uploads::find(&server.db, me.session.person, id).await?.ok_or_else(gone)?;
    server.is_still_there(&upload).await?.then_some(()).ok_or_else(gone)?;
    let (bytes_here, bytes_total, file) = (upload.bytes_here, upload.bytes_total, upload.file);
    Ok((answer(Some(&upload)), Json(Progress { bytes_here, bytes_total, file })))
}

/// Cancels it. What is here already goes away.
#[delete("/api/uploads/{id}")]
async fn cancel(server: Server, me: LoggedIn, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let _turn = server.running.take(id, &server.shutdown).await?;
    let upload = uploads::find(&server.db, me.session.person, id).await?.ok_or_else(gone)?;
    server.remove(&me, &upload).await?;
    Ok(StatusCode::NO_CONTENT)
}

impl Server {
    /// The bytes that come with the beginning. If that fails, nobody ever hears the address of this
    /// upload, so nobody can go on with it.
    async fn first(self, me: LoggedIn, id: Uuid, body: Body) -> ApiResult<Upload> {
        tokio::spawn(async move {
            let first = self.receive(&me, id, 0, body).await;
            if first.is_err()
                && let Some(upload) = uploads::find(&self.db, me.session.person, id).await?
            {
                self.remove(&me, &upload).await?;
            }
            first
        })
        .await
        .map_err(ApiError::internal)?
    }

    /// Goes on alone: if the connection breaks, what came until then still has to be saved.
    async fn go_on(self, me: LoggedIn, id: Uuid, offset: i64, body: Body) -> ApiResult<Upload> {
        tokio::spawn(async move { self.receive(&me, id, offset, body).await })
            .await
            .map_err(ApiError::internal)?
    }

    async fn receive(&self, me: &LoggedIn, id: Uuid, offset: i64, body: Body) -> ApiResult<Upload> {
        let (db, person) = (&self.db, me.session.person);
        let turn = self.running.take(id, &self.shutdown).await?;
        let upload = uploads::find(db, person, id).await?.ok_or_else(gone)?;
        need_folder(db, me, upload.folder, Level::Edit).await?;
        if offset != upload.bytes_here {
            return Err(other_bytes());
        }
        let Some(on_disk) = upload.arriving() else {
            return Ok(upload); // it is a file already
        };
        let mut fingerprint = Fingerprint::default();
        let mut writer = if offset == 0 {
            self.disk.remove(&on_disk.path).await?; // from an attempt that nobody confirmed
            self.disk.create(&on_disk.path).await.map_err(disk_error)?
        } else {
            // The bytes can be missing after a restore from a backup, and the fingerprint after an
            // update that counts it in another way. Then it begins again.
            let before = Fingerprint::go_on(&upload.hash_state);
            let writer = match self.disk.go_on(&on_disk.path, offset.cast_unsigned()).await {
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::UnexpectedEof) => {
                    None
                }
                writer => Some(writer.map_err(disk_error)?),
            };
            let (Some(before), Some(writer)) = (before, writer) else {
                uploads::reached(db, id, 0, &[]).await?;
                return Err(other_bytes());
            };
            fingerprint = before;
            writer
        };

        let total = upload.bytes_total.cast_unsigned();
        let ended = self.write(&turn, id, total, body, &mut writer, &mut fingerprint).await;
        if writer.bytes() < total {
            // Even if the connection broke, what is here stays here.
            if !writer.is_broken() {
                let saved = confirm(db, id, &mut writer, &fingerprint).await;
                ended.and(saved)?;
            } else {
                ended?;
            }
            return uploads::find(db, person, id).await?.ok_or_else(gone);
        }
        ended?;
        writer.confirm().await.map_err(disk_error)?;
        drop(writer);
        let content = Content { hash: fingerprint.finish(), bytes: total, position: 0 };
        let (folders, name) = way(&upload.path).ok_or_else(gone)?;
        let (changed_at, if_exists) = (upload.changed_at, upload.if_exists);
        let file = New { folders, name, changed_at, if_exists, content };
        let arrived = Arrived { on_disk: &on_disk, bytes: total, upload: Some(id) };
        save(db, &self.disk, me, upload.folder, arrived, &[file]).await?;
        uploads::find(db, person, id).await?.ok_or_else(gone)
    }

    /// Somebody can delete, move or replace the file and then send it again. That has to begin anew,
    /// and not end at once because all bytes were here before.
    async fn is_still_there(&self, upload: &Upload) -> ApiResult<bool> {
        let Some(file) = upload.file else { return Ok(true) };
        let Some(mut now) = uploads::became(&self.db, upload, file).await? else {
            return Ok(false);
        };
        let (folders, name) = way(&upload.path).ok_or_else(gone)?;
        // With "keep both" there can be a number after its name.
        let has_name = now.pop() == Some(name) || upload.if_exists == IfExists::KeepBoth;
        Ok(has_name && now == folders)
    }

    async fn remove(&self, me: &LoggedIn, upload: &Upload) -> ApiResult<()> {
        uploads::remove(&self.db, me.session.person, upload.id).await?;
        if let Some(arriving) = upload.arriving() {
            forget(&self.db, &self.disk, &arriving).await;
        }
        Ok(())
    }

    /// Writes what comes, until it is complete, breaks off, or somebody else goes on with it.
    async fn write(
        &self,
        turn: &Turn,
        id: Uuid,
        total: u64,
        body: Body,
        writer: &mut Writer,
        fingerprint: &mut Fingerprint,
    ) -> ApiResult<()> {
        let mut body = body.into_data_stream();
        let mut confirmed = writer.bytes();
        while writer.bytes() < total {
            let piece = tokio::select! {
                biased; // what is here already is never thrown away
                piece = body.next() => piece,
                () = turn.stop.cancelled() => {
                    let text = "This upload stopped here, and can go on.";
                    return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, text));
                }
            };
            let Some(piece) = piece else { break };
            let piece = piece.map_err(|_| ApiError::bad_request("The connection broke."))?;
            if writer.bytes() + piece.len() as u64 > total {
                return Err(ApiError::bad_request("These are more bytes than it should have."));
            }
            writer.write(&piece).await.map_err(disk_error)?;
            fingerprint.add(&piece);
            if writer.bytes() - confirmed >= CONFIRM_AFTER && writer.bytes() < total {
                confirm(&self.db, id, writer, fingerprint).await?;
                confirmed = writer.bytes();
                must_fit_on(&self.disk, 0)?;
            }
        }
        Ok(())
    }
}

/// Waits for the disk, and then writes down how far it is.
async fn confirm(db: &Db, id: Uuid, writer: &mut Writer, hash: &Fingerprint) -> ApiResult<()> {
    writer.confirm().await.map_err(disk_error)?;
    uploads::reached(db, id, writer.bytes().cast_signed(), &hash.pause()).await?;
    Ok(())
}

fn gone() -> ApiError {
    ApiError::not_found("This upload does not exist any more.")
}

fn other_bytes() -> ApiError {
    ApiError::conflict("Other bytes are needed. Ask how many are here.")
}

fn check_version(headers: &HeaderMap) -> ApiResult<()> {
    if headers.get(RESUMABLE).is_some_and(|version| version == VERSION) {
        return Ok(());
    }
    let text = format!("Only {RESUMABLE}: {VERSION} works here.");
    Err(ApiError::new(StatusCode::PRECONDITION_FAILED, text))
}

fn number(headers: &HeaderMap, name: HeaderName) -> ApiResult<i64> {
    let number = headers.get(&name).and_then(|value| value.to_str().ok()?.parse().ok());
    let number = number.filter(|number| *number >= 0);
    number.ok_or_else(|| ApiError::bad_request(format!("{name} has to be a number.")))
}

fn about(headers: &HeaderMap) -> Option<About> {
    let pairs = headers.get(METADATA)?.to_str().ok()?.split(',');
    let pairs = pairs.map(|pair| {
        let (name, value) = pair.trim().split_once(' ')?;
        let value = String::from_utf8(BASE64_STANDARD.decode(value).ok()?).ok()?;
        Some((name.to_owned(), Value::String(value)))
    });
    serde_json::from_value(Value::Object(pairs.collect::<Option<_>>()?)).ok()
}

/// The headers that every client of tus understands.
fn answer(upload: Option<&Upload>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(RESUMABLE, HeaderValue::from_static(VERSION));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(upload) = upload {
        headers.insert(OFFSET, upload.bytes_here.into());
        headers.insert(LENGTH, upload.bytes_total.into());
        let file = upload.file.and_then(|id| HeaderValue::from_str(&id.to_string()).ok());
        headers.extend(file.map(|file| (FILE, file)));
    }
    headers
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn never_two_at_the_same_time() {
        let (running, id) = (Running::default(), Uuid::now_v7());
        let is_taken = Arc::new(AtomicBool::new(false));
        let all = (0..3).map(|_| {
            let (running, is_taken) = (running.clone(), is_taken.clone());
            tokio::spawn(async move {
                for round in 0..20_000 {
                    let turn = running.take(id, &CancellationToken::new()).await.unwrap();
                    assert!(!is_taken.swap(true, SeqCst));
                    tokio::task::yield_now().await;
                    is_taken.store(false, SeqCst);
                    drop(turn);
                    for _ in 0..round % 5 {
                        tokio::task::yield_now().await; // sometimes nobody else waits
                    }
                }
            })
        });
        for one in all.collect::<Vec<_>>() {
            one.await.unwrap();
        }
        assert!(running.0.lock().unwrap().is_empty(), "nothing is left behind");
    }
}
