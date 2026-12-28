//! What takes the space in a drive: its biggest files and folders, older versions and the trash.

use std::collections::HashMap;

use axkit::prelude::*;
use raff_db::access::Level;
use raff_db::lists::{self, Found};
use raff_db::{Db, storage};
use serde::Serialize;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::need_drive;

const MOST: i64 = 100;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct StorageParts {
    /// Everything together. The same file twice needs no more space.
    used_bytes: i64,
    file_bytes: i64,
    /// Only older versions need these. They go away by themselves.
    version_bytes: i64,
    /// Only the trash needs these.
    trash_bytes: i64,
    /// The 100 biggest files.
    files: Vec<Found>,
    /// The 100 biggest folders. Their size is that of everything in them. A folder that has nearly
    /// nothing but one big folder in it is left out.
    folders: Vec<Found>,
}

/// What takes the space in a drive.
#[get("/api/drives/{id}/storage")]
async fn storage_parts(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<StorageParts>> {
    let mut db = db.acquire().await?;
    need_drive(&mut db, &me, id, Level::Edit).await?;
    let parts = storage::parts(&mut db, id).await?;
    let folders = storage::folders(&mut db, id, MOST as usize).await?;
    let person = me.session.person;
    let files = storage::files(&mut db, person, id, MOST).await?;
    let files = lists::some(&mut *db, person, &files).await?;
    let ids: Vec<_> = folders.iter().map(|&(id, _)| id).collect();
    let sizes: HashMap<_, _> = folders.into_iter().collect();
    let mut folders = lists::some(&mut *db, person, &ids).await?;
    for folder in &mut folders {
        folder.item.bytes = sizes.get(&folder.item.id).copied().unwrap_or(0);
    }
    Ok(Json(StorageParts {
        used_bytes: parts.used,
        file_bytes: parts.used - parts.versions - parts.trash,
        version_bytes: parts.versions,
        trash_bytes: parts.trash,
        files,
        folders,
    }))
}
