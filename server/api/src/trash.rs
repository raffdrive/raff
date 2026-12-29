//! Deleting, and everything that takes it back: the trash and older versions.

use axkit::prelude::*;
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, Node};
use raff_db::saving::{self, Files};
use raff_db::trash::{self, After, TrashItem};
use raff_db::versions::{self, Version};
use raff_db::{Db, PgConnection, keeps};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::cleaning::Wake;
use crate::device::LoggedIn;
use crate::files::{
    Part, gone, hold, hold_item, is_kept, must_take_from, need, need_drive, top_stays,
};
use crate::saving::free_name;
use crate::scanning::Scanning;

/// So many days things stay in the trash, and versions after a newer one replaced them.
#[derive(Clone, Copy)]
pub struct KeepDays(pub i32);

/// Puts a file or folder into the trash.
#[delete("/api/items/{id}")]
async fn to_trash(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    throw_away(&db, &me, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn throw_away(db: &Db, me: &LoggedIn, id: Uuid) -> ApiResult<()> {
    let (mut tx, node, _) = hold_item(db, me, id, None, None, true).await?;
    throw_in(&mut tx, me, &node).await?;
    Ok(tx.commit().await?)
}

/// As a part of a bigger change. Whoever does that holds its drive already.
pub async fn throw_in(tx: &mut PgConnection, me: &LoggedIn, node: &Node) -> ApiResult<()> {
    let from = node.parent.ok_or_else(top_stays)?;
    must_take_from(&mut *tx, me, from, Level::Edit).await?;
    if trash::add(&mut *tx, node.id, me.session.person).await? {
        changes::left(&mut *tx, node.drive, node.id, from, Kind::Trashed).await?;
        let detail = json!({ "name": node.name });
        actions::add_about(tx, me.who(), What::Trashed, node, detail).await?;
    }
    Ok(())
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Trash {
    /// After so many days things in the trash are gone for ever.
    days: i32,
    items: Vec<TrashItem>,
    /// If there is more after these: ask for it with this as `after`.
    next: Option<String>,
}

/// What is in the trash of a drive, the newest first.
#[get("/api/drives/{id}/trash")]
async fn show(
    State(db): State<Db>,
    State(KeepDays(days)): State<KeepDays>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(part): Query<Part>,
) -> ApiResult<Json<Trash>> {
    need_drive(&mut *db.acquire().await?, &me, id, Level::Edit).await?;
    let after: Option<After> = part.after()?;
    let mut items = trash::list(&db, id, days, after.as_ref(), part.most() + 1).await?;
    let next = part.cut::<_, After>(&mut items)?;
    Ok(Json(Trash { days, items, next }))
}

#[derive(Serialize, ToSchema)]
struct Back {
    /// Where it is now: the folder it was in, or the top folder if that one is gone.
    folder: Uuid,
    /// The name can have a number now, if somebody else took it.
    name: String,
}

/// Takes something out of the trash again.
#[post("/api/items/{id}/restore")]
async fn take_back(
    State(db): State<Db>,
    State(KeepDays(days)): State<KeepDays>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Back>> {
    let person = me.session.person;
    let drive = trash::find(&db, person, id, days).await?.ok_or_else(gone)?.drive;
    // Nobody is deleting it right now, and nobody moves the folder it goes to.
    let mut tx = hold(&db, &[drive], true).await?;
    let there = trash::find(&mut *tx, person, id, days).await?;
    let there = there.filter(|there| there.drive == drive).ok_or_else(gone)?;
    let can_edit = |level: Option<Level>| level >= Some(Level::Edit);
    let folder = if can_edit(there.level) {
        there.folder
    } else if can_edit(there.level_top) {
        there.top
    } else {
        return Err(gone());
    };
    // Its folder can be in the trash itself, and kept.
    if keeps::is_lost(&mut *tx, there.folder, folder).await? {
        return Err(is_kept());
    }
    let name = free_name(&mut tx, folder, &there.name, |_| false).await?;
    if !trash::take_back(&mut *tx, id, folder, &name).await? {
        return Err(ApiError::conflict("Somebody just took this name. Try again."));
    }
    changes::add(&mut *tx, there.drive, &[id], Kind::Restored).await?;
    let node = Node {
        id,
        drive: there.drive,
        parent: Some(folder),
        is_folder: there.is_folder,
        name: name.clone(),
        level: Level::Edit,
    };
    let detail = json!({ "name": name });
    actions::add_about(&mut *tx, me.who(), What::Restored, &node, detail).await?;
    tx.commit().await?;
    Ok(Json(Back { folder, name }))
}

/// Deletes something in the trash for ever.
#[delete("/api/trash/{id}")]
async fn delete(
    State(db): State<Db>,
    State(wake): State<Wake>,
    State(KeepDays(days)): State<KeepDays>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let there = trash::find(&mut *tx, me.session.person, id, days).await?.ok_or_else(gone)?;
    let drive = need_drive(&mut tx, &me, there.drive, Level::Manage).await?;
    trash::end(&mut *tx, id).await?;
    let node = Node { id, is_folder: there.is_folder, name: there.name, ..drive };
    let detail = json!({ "name": node.name });
    actions::add_about(&mut *tx, me.who(), What::Deleted, &node, detail).await?;
    tx.commit().await?;
    wake.now();
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes everything in the trash of a drive for ever.
#[delete("/api/drives/{id}/trash")]
async fn empty(
    State(db): State<Db>,
    State(wake): State<Wake>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let drive = need_drive(&mut tx, &me, id, Level::Manage).await?;
    trash::end_all(&mut *tx, id).await?;
    actions::add_about(&mut *tx, me.who(), What::TrashEmptied, &drive, json!({})).await?;
    tx.commit().await?;
    wake.now();
    Ok(StatusCode::NO_CONTENT)
}

/// The older versions of a file, and the newest.
#[get("/api/files/{id}/versions")]
async fn show_versions(
    State(db): State<Db>,
    State(KeepDays(days)): State<KeepDays>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Version>>> {
    need(&db, &me, id, Level::View).await?;
    Ok(Json(versions::list(&db, id, days).await?))
}

/// Makes an older version the newest again. The one that is the newest now stays as an older one.
#[post("/api/files/{id}/versions/{version}/restore")]
async fn restore_version(
    State(db): State<Db>,
    State(scanning): State<Scanning>,
    State(KeepDays(days)): State<KeepDays>,
    me: LoggedIn,
    Path((id, version)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let person = me.session.person;
    let (mut tx, file, _) = hold_item(&db, &me, id, None, None, false).await?;
    let gone = || ApiError::not_found("This version is gone.");
    let old = versions::find_old(&mut *tx, id, version, days).await?.ok_or_else(gone)?;
    // The new version is from me, so it opens at once for me. That must not be a way around the scan.
    let bytes =
        files::content(&mut *tx, person, id, Some(version), days).await?.ok_or_else(gone)?;
    scanning.may_open(&bytes)?;
    let files = Files {
        ids: vec![id],
        versions: vec![Uuid::now_v7()],
        contents: vec![old.content],
        bytes: vec![old.bytes],
        changed_at: vec![Some(old.changed_at)],
        ..Files::default()
    };
    saving::replace(&mut *tx, person, &files).await?;
    saving::add_versions(&mut *tx, person, &files).await?;
    changes::add(&mut *tx, file.drive, &[id], Kind::Saved).await?;
    let detail = json!({ "name": file.name });
    actions::add_about(&mut *tx, me.who(), What::VersionRestored, &file, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
