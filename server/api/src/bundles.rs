//! Many small files in one request. They go into one file on the disk, so the disk has to confirm
//! only once.

use axkit::axum::extract::multipart::{Field, MultipartError};
use axkit::axum::http::{HeaderMap, header};
use axkit::prelude::*;
use raff_core::disk::{Disk, Pack};
use raff_core::name;
use raff_db::access::Level;
use raff_db::{Db, drives, saving};
use serde::Deserialize;
use time::{OffsetDateTime, serde::rfc3339};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::need_folder;
use crate::saving::{IfExists, New, Outcome, forget, save};

const MOST_FILES: usize = 256;
const MOST_BYTES: usize = 10 * 1024 * 1024;
const MOST_BYTES_OF_LIST: usize = 1024 * 1024;

/// Bigger files come one by one, see uploads.rs.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct NewFile {
    /// Its name, with folders if it has any: `Trip/Day 1/boat.jpg`. Missing folders are made.
    path: String,
    /// When it was changed on the device it comes from.
    #[serde(default, with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
    #[serde(default)]
    if_exists: IfExists,
}

/// Only for the description of the API.
#[derive(ToSchema)]
#[expect(dead_code, reason = "the form is read by hand, piece by piece")]
struct Bundle {
    /// First the list of all files, as JSON.
    files: Vec<NewFile>,
    /// Then the files themselves, in the same order. This name is not looked at.
    #[schema(format = Binary, content_media_type = "application/octet-stream")]
    file: Vec<String>,
}

/// Saves up to 256 small files, together at most 10 MB. The answer says for each one whether it is
/// saved. Saved means: on the disk, and nothing can take it away any more.
#[post(
    "/api/folders/{id}/files",
    body_limit = MOST_BYTES,
    timeout = none,
    request_body(content = Bundle, content_type = "multipart/form-data")
)]
async fn add_files(
    State(db): State<Db>,
    State(disk): State<Disk>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    mut form: Multipart,
) -> ApiResult<Json<Vec<Outcome>>> {
    let folder = need_folder(&db, &me, id, Level::Edit).await?;
    let length =
        headers.get(header::CONTENT_LENGTH).and_then(|bytes| bytes.to_str().ok()?.parse().ok());
    must_fit(&db, &disk, folder.drive, length.unwrap_or(MOST_BYTES as u64)).await?;

    let list = next_field(&mut form).await?.text().await.map_err(broken)?;
    if list.len() > MOST_BYTES_OF_LIST {
        return Err(unreadable());
    }
    let list: Vec<NewFile> = serde_json::from_str(&list).map_err(|_| unreadable())?;
    if list.len() > MOST_FILES {
        return Err(ApiError::bad_request(format!("At most {MOST_FILES} files at once.")));
    }

    // On its own: if the connection breaks, what came until then still has to leave the disk.
    let saved = tokio::spawn(receive(db, disk, me, id, list, form)).await;
    Ok(Json(saved.map_err(ApiError::internal)??))
}

async fn receive(
    db: Db,
    disk: Disk,
    me: LoggedIn,
    folder: Uuid,
    list: Vec<NewFile>,
    mut form: Multipart,
) -> ApiResult<Vec<Outcome>> {
    let arriving = saving::begin(&db, ".tar").await?;
    let saved = async {
        let mut pack = Pack::new(disk.create(&arriving.path).await?);
        // For each file either what became of it already, or nothing yet.
        let (mut outcomes, mut new) = (Vec::new(), Vec::new());
        for file in list {
            let mut field = next_field(&mut form).await?;
            let Some((folders, name)) = way(&file.path) else {
                outcomes.push(Some(Outcome::problem(file.path, "No file can have this name.")));
                continue; // asking for the next field skips this one
            };
            while let Some(bytes) = field.chunk().await.map_err(broken)? {
                pack.write(&bytes).await?;
            }
            let content = pack.end_file().await?;
            let (changed_at, if_exists) = (file.changed_at, file.if_exists);
            new.push(New { folders, name, changed_at, if_exists, content });
            outcomes.push(None);
        }
        let bytes = pack.confirm().await?;
        let mut saved = save(&db, &disk, &me, folder, (&arriving, bytes), &new).await?.into_iter();
        let outcomes = outcomes.into_iter().map(|outcome| outcome.or_else(|| saved.next()));
        Ok(outcomes.map(Option::unwrap_or_default).collect())
    };
    let saved = saved.await;
    if saved.is_err() {
        forget(&db, &disk, &arriving).await;
    }
    saved
}

async fn next_field(form: &mut Multipart) -> ApiResult<Field<'_>> {
    form.next_field().await.map_err(broken)?.ok_or_else(unreadable)
}

/// It is too much, or the connection broke. That is not a mistake of the server.
fn broken(error: MultipartError) -> ApiError {
    match error.status() {
        StatusCode::PAYLOAD_TOO_LARGE => error.into(),
        _ => unreadable(),
    }
}

fn unreadable() -> ApiError {
    ApiError::bad_request("This is not a list of files, followed by the files.")
}

/// Splits `Trip/Day 1/boat.jpg` into its folders and its name. Nothing if one of them is not
/// possible.
pub fn way(path: &str) -> Option<(Vec<String>, String)> {
    let mut folders = path.split('/').map(name::checked).collect::<Option<Vec<_>>>()?;
    let name = folders.pop()?;
    Some((folders, name))
}

/// Says no before the bytes come, not after.
pub async fn must_fit(db: &Db, disk: &Disk, drive: Uuid, bytes: u64) -> ApiResult<()> {
    let full = |text: &str| ApiError::new(StatusCode::INSUFFICIENT_STORAGE, text);
    if drives::room(db, drive).await?.is_some_and(|room| room < bytes.cast_signed()) {
        return Err(full("This drive is full."));
    }
    if !disk.has_room(bytes)? {
        return Err(full("The server is full. Please tell your admin."));
    }
    Ok(())
}
