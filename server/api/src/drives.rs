//! Drives: the own one of everybody, shared ones, and how much fits into them.

use axkit::prelude::*;
use raff_core::disk::Disk;
use raff_db::access::{self, Level};
use raff_db::actions::{self, What};
use raff_db::drives::{self, Drive, DriveDetails};
use raff_db::{Db, settings};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::{Admin, LoggedIn};
use crate::files::hold;
use crate::login::checked_name;
use crate::looking::Looking;

const LIMIT: &str = "drive_limit";

/// How many bytes fit into every drive, if an environment variable says so. It is written into the
/// database at every start, so everything else looks only there.
#[derive(Clone, Copy)]
pub struct FixedLimit(pub Option<i64>);

impl FixedLimit {
    pub async fn start(self, db: &Db) -> Result<(), String> {
        let Some(limit) = self.0 else { return Ok(()) };
        settings::set(db, LIMIT, limit).await.map_err(|e| e.to_string())
    }
}

/// All drives I can open, my own one first.
#[get("/api/drives")]
async fn my_drives(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<Drive>>> {
    Ok(Json(drives::of_person(&db, me.session.person).await?))
}

fn no_drive() -> ApiError {
    ApiError::not_found("This drive does not exist.")
}

fn checked_limit(limit: Option<i64>) -> ApiResult<Option<i64>> {
    let is_wrong = limit.is_some_and(|limit| limit < 0);
    (!is_wrong).then_some(limit).ok_or_else(|| ApiError::bad_request("This limit is too small."))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Search {
    /// Any part of the name of a shared drive, or of the name or email of a person. Without it: all
    /// shared drives.
    #[serde(default)]
    text: String,
}

/// Drives and how full they are. What is in them, admins do not see.
#[get("/api/admin/drives")]
async fn list_drives(
    State(db): State<Db>,
    _: Admin,
    Query(search): Query<Search>,
) -> ApiResult<Json<Vec<DriveDetails>>> {
    if search.text.contains('\0') {
        return Ok(Json(vec![]));
    }
    Ok(Json(drives::search(&db, search.text.trim()).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct SharedDrive {
    name: String,
    /// Nothing: the limit for all drives counts.
    limit_bytes: Option<i64>,
}

#[derive(Serialize, ToSchema)]
struct NewDrive {
    id: Uuid,
    /// Its top folder.
    folder: Uuid,
}

/// Makes a shared drive. It belongs to nobody, so its files stay when somebody leaves. At first
/// only the admin who made it can open it.
#[post("/api/admin/drives")]
async fn add_drive(
    State(db): State<Db>,
    Admin(me): Admin,
    Json(new): Json<SharedDrive>,
) -> ApiResult<Json<NewDrive>> {
    me.must_be_confirmed()?;
    let (name, limit) = (checked_name(&new.name)?, checked_limit(new.limit_bytes)?);
    let person = me.session.person;
    let mut tx = db.begin().await?;
    let (id, folder) = drives::add_shared(&mut *tx, name, limit).await?;
    access::give(&mut *tx, folder, Some(person), None, Level::Manage, person).await?;
    let detail = json!({ "drive": id, "name": name, "limitBytes": limit });
    actions::add(&mut *tx, me.who(), What::DriveAdded, detail).await?;
    tx.commit().await?;
    Ok(Json(NewDrive { id, folder }))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ChangeDrive {
    /// Only for a shared drive.
    name: Option<String>,
    /// Nothing: the limit for all drives counts.
    limit_bytes: Option<i64>,
}

/// Changes the limit of a drive, and the name of a shared one.
#[put("/api/admin/drives/{id}")]
async fn change_drive(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
    Json(new): Json<ChangeDrive>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let name = new.name.as_deref().map(checked_name).transpose()?;
    let limit = checked_limit(new.limit_bytes)?;
    let mut tx = db.begin().await?;
    drives::change(&mut *tx, id, name, limit).await?.then_some(()).ok_or_else(no_drive)?;
    let detail = json!({ "drive": id, "name": name, "limitBytes": limit });
    actions::add(&mut *tx, me.who(), What::DriveChanged, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes a shared drive that is empty, also its trash. So nobody can delete everything of a
/// company with one click.
#[delete("/api/admin/drives/{id}")]
async fn remove_drive(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = hold(&db, &[id], true).await?;
    if !drives::remove(&mut *tx, id).await? {
        let text = "Only a shared drive with nothing in it can be removed. Empty its trash too.";
        return Err(ApiError::conflict(text));
    }
    actions::add(&mut *tx, me.who(), What::DriveRemoved, json!({ "drive": id })).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct StorageSettings {
    /// For every drive without a limit of its own. Nothing means no limit.
    limit_bytes: Option<i64>,
    /// It comes from an environment variable. Only there can it be changed.
    is_fixed: bool,
    /// What still fits on the disk of the server.
    disk_free: u64,
    disk_bytes: u64,
}

#[get("/api/admin/storage")]
async fn storage_settings(
    State(db): State<Db>,
    State(fixed): State<FixedLimit>,
    State(disk): State<Disk>,
    _: Admin,
) -> ApiResult<Json<StorageSettings>> {
    let limit_bytes = settings::get::<Option<i64>>(&db, LIMIT).await?.flatten();
    let room = disk.room().await?;
    Ok(Json(StorageSettings {
        limit_bytes,
        is_fixed: fixed.0.is_some(),
        disk_free: room.free,
        disk_bytes: room.all,
    }))
}

/// What Raff itself needs beside the files, in bytes. It counts for nobody's limit.
#[derive(Serialize, ToSchema)]
struct OwnStorage {
    database: i64,
    /// All words of all files.
    words: u64,
    /// What the files are about.
    meanings: u64,
    /// Small pictures and other previews.
    previews: u64,
}

#[get("/api/admin/storage/own")]
async fn own_storage(
    State(db): State<Db>,
    State(looking): State<Looking>,
    _: Admin,
) -> ApiResult<Json<OwnStorage>> {
    let needs = looking.cache.needs().await?;
    Ok(Json(OwnStorage {
        database: raff_db::bytes(&db).await?,
        words: needs.words,
        meanings: needs.meanings,
        previews: needs.pictures,
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct NewLimit {
    /// Nothing means no limit.
    limit_bytes: Option<i64>,
}

/// How many bytes fit into every drive without a limit of its own.
#[put("/api/admin/storage")]
async fn set_limit(
    State(db): State<Db>,
    State(fixed): State<FixedLimit>,
    Admin(me): Admin,
    Json(new): Json<NewLimit>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    fixed.0.is_none().then_some(()).ok_or_else(crate::admin::fixed)?;
    let limit = checked_limit(new.limit_bytes)?;
    let mut tx = db.begin().await?;
    settings::set(&mut *tx, LIMIT, limit).await?;
    let detail = json!({ "limitBytes": limit });
    actions::add(&mut *tx, me.who(), What::LimitChanged, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
