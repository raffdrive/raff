//! Files and folders: looking around, new folders, other names and other places.

use axkit::prelude::*;
use raff_core::name;
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, Above, DEEPEST, Item, Node};
use raff_db::{Db, PgConnection, PgExecutor, drives};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::LoggedIn;

/// The file or folder, if I may do so much with it.
pub async fn need(
    db: impl PgExecutor<'_>,
    me: &LoggedIn,
    id: Uuid,
    level: Level,
) -> ApiResult<Node> {
    let node = files::find(db, me.session.person, id).await?.ok_or_else(gone)?;
    (node.level >= level).then_some(node).ok_or_else(too_little)
}

/// Like [`need`], and it has to be a folder.
pub async fn need_folder(
    db: impl PgExecutor<'_>,
    me: &LoggedIn,
    id: Uuid,
    level: Level,
) -> ApiResult<Node> {
    let node = need(db, me, id, level).await?;
    node.is_folder.then_some(node).ok_or_else(gone)
}

/// Like [`need_folder`], to add something. It stays where it is until this transaction ends.
pub async fn hold_folder(tx: &mut PgConnection, me: &LoggedIn, id: Uuid) -> ApiResult<Node> {
    let mut folder = need_folder(&mut *tx, me, id, Level::Edit).await?;
    loop {
        drives::hold(&mut *tx, folder.drive).await?;
        let now = need_folder(&mut *tx, me, id, Level::Edit).await?;
        if now.drive == folder.drive {
            return Ok(now);
        }
        folder = now; // it was just moved to another drive
    }
}

/// The top folder of the drive with this ID.
pub async fn need_drive(
    db: &mut PgConnection,
    me: &LoggedIn,
    id: Uuid,
    level: Level,
) -> ApiResult<Node> {
    let top = files::top(&mut *db, id).await?.ok_or_else(gone)?;
    need(db, me, top, level).await
}

/// To take something away from a folder I have to be allowed to change that folder too. It is not
/// enough that somebody shared one file in it with me.
pub async fn must_take_from(db: impl PgExecutor<'_>, me: &LoggedIn, folder: Uuid) -> ApiResult<()> {
    let folder = files::find(db, me.session.person, folder).await?;
    let can_edit = folder.is_some_and(|folder| folder.level >= Level::Edit);
    can_edit.then_some(()).ok_or_else(too_little)
}

fn too_little() -> ApiError {
    ApiError::forbidden("You are not allowed to do this here.")
}

pub fn top_stays() -> ApiError {
    ApiError::conflict("The top folder of a drive stays as it is.")
}

pub fn gone() -> ApiError {
    ApiError::not_found("This does not exist any more, or you may not open it.")
}

fn bad_name() -> ApiError {
    ApiError::bad_request("No file can have this name.")
}

fn taken() -> ApiError {
    ApiError::conflict("There is already something with this name.")
}

pub fn too_deep() -> String {
    format!("Folders can be at most {DEEPEST} levels deep.")
}

/// All drives I can open, my own one first.
#[get("/api/drives")]
async fn my_drives(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<drives::Drive>>> {
    Ok(Json(drives::of_person(&db, me.session.person).await?))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Part {
    /// The last one of the part before.
    pub after: Option<Uuid>,
    /// How many at once, up to 1000.
    #[serde(default = "a_screen_full")]
    pub most: i64,
}

fn a_screen_full() -> i64 {
    200
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Folder {
    drive: Uuid,
    level: Level,
    /// The way here from the highest folder that I may open. The last one is this folder.
    way: Vec<Above>,
    items: Vec<Item>,
    /// There is more after these.
    has_more: bool,
}

/// What is in a folder: folders first, both by name.
#[get("/api/folders/{id}")]
async fn open_folder(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(part): Query<Part>,
) -> ApiResult<Json<Folder>> {
    let folder = need_folder(&db, &me, id, Level::View).await?;
    let most = part.most.clamp(1, 1000);
    let way = files::way_to(&db, me.session.person, id).await?;
    let mut items = files::list(&db, id, part.after, most + 1).await?;
    let has_more = items.len() as i64 > most;
    items.truncate(most as usize);
    Ok(Json(Folder { drive: folder.drive, level: folder.level, way, items, has_more }))
}

#[derive(Deserialize, ToSchema)]
struct NewFolder {
    name: String,
}

#[derive(Serialize, ToSchema)]
struct Added {
    id: Uuid,
}

/// Makes a new folder.
#[post("/api/folders/{id}/folders")]
async fn add_folder(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(new): Json<NewFolder>,
) -> ApiResult<Json<Added>> {
    let name = name::checked(&new.name).ok_or_else(bad_name)?;
    let mut tx = db.begin().await?;
    let folder = hold_folder(&mut tx, &me, id).await?;
    if files::depth(&mut *tx, id).await? >= DEEPEST {
        return Err(ApiError::conflict(too_deep()));
    }
    let person = me.session.person;
    let id = files::add_folder(&mut *tx, &folder, &name, person).await?.ok_or_else(taken)?;
    changes::add(&mut *tx, folder.drive, &[id], Kind::Saved).await?;
    let new = Node { id, ..folder };
    let detail = json!({ "name": name });
    actions::add_about(&mut *tx, me.who(), What::FolderAdded, &new, detail).await?;
    tx.commit().await?;
    Ok(Json(Added { id }))
}

/// Only what should change.
#[derive(Deserialize, ToSchema)]
struct NewPlace {
    name: Option<String>,
    folder: Option<Uuid>,
}

/// Gives a file or folder another name, or puts it into another folder.
#[patch("/api/items/{id}")]
async fn move_item(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(new): Json<NewPlace>,
) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let node = need(&mut *tx, &me, id, Level::Edit).await?;
    let from = node.parent.ok_or_else(top_stays)?;
    let to = new.folder.unwrap_or(from);
    let name = match &new.name {
        Some(name) => name::checked(name).ok_or_else(bad_name)?,
        None => node.name.clone(),
    };
    if to != from {
        must_take_from(&mut *tx, &me, from).await?;
        if node.is_folder {
            drives::lock(&mut *tx, node.drive).await?;
        }
        let target = need_folder(&mut *tx, &me, to, Level::Edit).await?;
        if target.drive != node.drive {
            return Err(ApiError::conflict("This folder is in another drive."));
        }
        if node.is_folder {
            if files::is_inside(&mut *tx, to, id).await? {
                return Err(ApiError::conflict("A folder cannot be inside itself."));
            }
            let (above, below) =
                (files::depth(&mut *tx, to).await?, files::height(&mut *tx, id).await?);
            if above + 1 + below > DEEPEST {
                return Err(ApiError::conflict(too_deep()));
            }
        }
    }
    if !files::put(&mut *tx, id, to, &name).await? {
        return Err(taken());
    }
    changes::add(&mut *tx, node.drive, &[id], Kind::Moved).await?;
    if to != from {
        let detail = json!({ "name": name, "from": from, "to": to });
        actions::add_about(&mut *tx, me.who(), What::Moved, &node, detail).await?;
    }
    if name != node.name {
        let detail = json!({ "from": node.name, "to": name });
        actions::add_about(&mut *tx, me.who(), What::Renamed, &node, detail).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
