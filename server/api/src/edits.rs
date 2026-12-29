//! Small changes to a file: a picture that is turned, mirrored, cut or smaller, and a text that
//! somebody goes on writing. They become its newest version, so the one from before can always come
//! back.

use std::fs::File;

use axkit::axum::body::Bytes;
use axkit::prelude::*;
use raff_core::disk::{Content, Disk, Fingerprint};
use raff_core::helper::{Helper, PATIENCE};
use raff_core::name;
use raff_db::access::Level;
use raff_db::saving::{self, Arriving, IfExists};
use raff_db::{Db, files};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::time::timeout;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::looking::{Looking, MORE_MEMORY};
use crate::saving::{Arrived, New, disk_error, forget, must_fit, save, save_version};
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::{Turns, Work};

const PIECE: usize = 128 * 1024;
/// No picture that fits into the memory of the helper has more bytes.
const MOST: u64 = MORE_MEMORY as u64 * 1024 * 1024;
/// Nobody writes more than that by hand.
const MOST_WRITTEN: usize = 5_000_000;
/// What every browser shows stays what it is. Everything else becomes a JPEG next to the old file.
const STAYS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// All of it happens in this order.
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Edit {
    /// The version that somebody was looking at.
    version: Uuid,
    /// Left and right change places.
    is_mirrored: bool,
    /// So many quarters to the right.
    #[schema(maximum = 3)]
    turns: u8,
    /// What stays of it, as it stands then.
    crop: Option<Crop>,
    /// So many pixels wide in the end. It never gets bigger than it was.
    width: Option<u32>,
}

/// Parts of the width and the height, all from 0 to 1.
#[derive(Deserialize, Serialize, ToSchema)]
struct Crop {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

#[derive(Serialize, ToSchema)]
struct Edited {
    /// The same file, or the new one beside it.
    id: Uuid,
}

/// Turns, mirrors, cuts or shrinks a picture. The result is a new version of the file, and keeps the
/// date and the place of a photo. A picture that no browser shows, such as HEIC, stays as it is, and
/// the result is a JPEG next to it.
#[post("/api/files/{id}/edit", timeout = 300)]
async fn edit_picture(
    State(db): State<Db>,
    State(disk): State<Disk>,
    settings: (State<Scanning>, State<KeepDays>, State<Looking>, State<Turns>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(how): Json<Edit>,
) -> ApiResult<Json<Edited>> {
    let (State(scanning), State(KeepDays(days)), State(looking), State(turns)) = settings;
    let file = need(&db, &me, id, Level::Edit).await?;
    let old = files::content(&db, me.session.person, id, Some(how.version), days).await?;
    let old = old.ok_or_else(gone)?;
    scanning.may_open(&old)?;
    let bytes = old.bytes.cast_unsigned();
    must_fit(&db, &disk, file.drive, bytes).await?;
    let helper = looking.helper().ok_or_else(|| {
        ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "raff-helper is not installed.")
    })?;
    let how = serde_json::to_string(&how)?;

    // Whoever goes away while they wait leaves nothing behind.
    let one = turns.one_more((me.session.person, None)).await?;
    let (memory, works) = (turns.memory(MORE_MEMORY).await?, turns.processor(Work::Now).await?);
    // On its own: if the connection breaks, the file that nobody needs then still has to go.
    let edited = tokio::spawn(async move {
        let _until_the_end = (one, memory, works);
        let old = disk.alone(&old.path, old.position.cast_unsigned(), bytes).await?;
        let on_disk = &saving::begin(&db, "").await?;
        let edited = async {
            let content = change(&disk, on_disk, &helper, old, &how).await?;
            must_fit(&db, &disk, file.drive, content.bytes).await?;
            let arrived = Arrived { on_disk, bytes: content.bytes, upload: None };
            let (first, ending) = name::split(&file.name);
            if ending.is_none_or(|ending| STAYS.contains(&ending.to_lowercase().as_str())) {
                save_version(&db, &disk, &me, id, None, (arrived, &content, None)).await?;
                return Ok(id);
            }
            let folder = file.parent.ok_or_else(gone)?;
            let (name, if_exists) = (name::with_end(first, ".jpg"), IfExists::KeepBoth);
            let new = New { folders: Vec::new(), name, changed_at: None, if_exists, content };
            let saved = save(&db, &disk, &me, folder, arrived, &[new]).await?;
            saved.into_iter().find_map(|new| new.id).ok_or_else(gone)
        };
        let edited = edited.await;
        if edited.is_err() {
            forget(&db, &disk, on_disk).await;
        }
        edited
    });
    let id = edited.await.map_err(ApiError::internal)??;
    Ok(Json(Edited { id }))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Before {
    /// The version that somebody changed.
    version: Uuid,
}

#[derive(Serialize, ToSchema)]
struct Written {
    version: Uuid,
}

/// Saves what somebody wrote as the newest version of a file, up to 5 MB. If somebody else saved the
/// file after the version it began with, the answer is 409 and nothing changes.
#[put(
    "/api/files/{id}/content",
    body_limit = MOST_WRITTEN,
    request_body(content = Vec<u8>, content_type = "application/octet-stream")
)]
async fn write_file(
    State(db): State<Db>,
    State(disk): State<Disk>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(before): Query<Before>,
    bytes: Bytes,
) -> ApiResult<Json<Written>> {
    let file = need(&db, &me, id, Level::Edit).await?;
    let length = bytes.len() as u64;
    must_fit(&db, &disk, file.drive, length).await?;
    // On its own: if the connection breaks, what came until then still has to leave the disk.
    let written = tokio::spawn(async move {
        let on_disk = &saving::begin(&db, "").await?;
        let written = async {
            let mut writer = disk.create(&on_disk.path).await.map_err(disk_error)?;
            let mut fingerprint = Fingerprint::default();
            fingerprint.add(&bytes);
            writer.write(&bytes).await.map_err(disk_error)?;
            writer.confirm().await.map_err(disk_error)?;
            let content = Content { hash: fingerprint.finish(), bytes: length, position: 0 };
            let arrived = Arrived { on_disk, bytes: length, upload: None };
            let file = (arrived, &content, None);
            save_version(&db, &disk, &me, id, Some(before.version), file).await
        };
        let written = written.await;
        if written.is_err() {
            forget(&db, &disk, on_disk).await;
        }
        written
    });
    let version = written.await.map_err(ApiError::internal)??;
    Ok(Json(Written { version }))
}

/// Writes the new picture to the disk. It only counts if the helper ends well.
async fn change(
    disk: &Disk,
    on_disk: &Arriving,
    helper: &Helper,
    old: File,
    how: &str,
) -> ApiResult<Content> {
    let mut writer = disk.create(&on_disk.path).await.map_err(disk_error)?;
    let mut fingerprint = Fingerprint::default();
    let mut helper = helper.edit(old, MORE_MEMORY, how)?;
    let change = async {
        if let Some(out) = helper.out() {
            let (mut out, mut piece) = (out.take(MOST), Vec::with_capacity(PIECE));
            while out.read_buf(&mut piece).await? > 0 {
                fingerprint.add(&piece);
                writer.write(&piece).await.map_err(disk_error)?;
                piece.clear();
            }
        }
        Ok::<_, ApiError>(helper.wait().await?.success())
    };
    if !timeout(PATIENCE, change).await.unwrap_or(Ok(false))? {
        let text = "This picture cannot be changed here: it moves, is damaged, or is too big.";
        return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, text));
    }
    writer.confirm().await.map_err(disk_error)?;
    Ok(Content { hash: fingerprint.finish(), bytes: writer.bytes(), position: 0 })
}
