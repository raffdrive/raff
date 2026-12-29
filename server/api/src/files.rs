//! Files and folders: looking around, new folders, other names and other places.

use std::time::Duration;

use axkit::prelude::*;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use raff_core::name;
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, Above, After, DEEPEST, Item, Node};
use raff_db::lists::{self, Found};
use raff_db::moving::{self, Moved};
use raff_db::{Db, PgConnection, PgExecutor, Tx, drives, keeps};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::saving::free_name;
use crate::trash::throw_in;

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

/// Begins a transaction in which folders stay where they are in these drives. `alone` means that
/// nobody else adds something there either. Whoever has to wait keeps no connection to the database
/// meanwhile: otherwise a few people who wait for one big move would stop everybody else.
pub async fn hold(db: &Db, drives: &[Uuid], alone: bool) -> ApiResult<Tx> {
    let is_free = async {
        let mut pause = Duration::from_millis(10);
        loop {
            let mut tx = db.begin().await?;
            let is_mine = match alone {
                true => drives::try_lock(&mut tx, drives).await?,
                false => drives::try_hold(&mut *tx, drives).await?,
            };
            if is_mine {
                return Ok(tx);
            }
            tx.rollback().await?;
            sleep(pause).await;
            pause = (pause * 2).min(Duration::from_secs(1));
        }
    };
    timeout(Duration::from_mins(3), is_free).await.unwrap_or_else(|_| {
        let text = "Somebody is moving a lot here right now. Try again in a few minutes.";
        Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, text))
    })
}

/// Like [`need_folder`], to add something. It stays where it is until this transaction ends.
pub async fn hold_folder(db: &Db, me: &LoggedIn, id: Uuid) -> ApiResult<(Tx, Node)> {
    let mut folder = need_folder(db, me, id, Level::Edit).await?;
    loop {
        let mut tx = hold(db, &[folder.drive], false).await?;
        let now = need_folder(&mut *tx, me, id, Level::Edit).await?;
        if now.drive == folder.drive {
            return Ok((tx, now));
        }
        folder = now; // it was just moved to another drive
    }
}

/// Something that I may change, and the folder it should go to, if that is another one. Both stay in
/// their drives until this transaction ends, and nobody else changes the item itself. If a folder
/// `leaves` its place, or something goes to another drive, nobody else moves anything there.
pub async fn hold_item(
    db: &Db,
    me: &LoggedIn,
    id: Uuid,
    to: Option<Uuid>,
    over: Option<Uuid>,
    leaves: bool,
) -> ApiResult<(Tx, Node, Option<Node>)> {
    let look = async |db: &mut PgConnection| {
        let item = need(&mut *db, me, id, Level::Edit).await?;
        let from = item.parent.ok_or_else(top_stays)?;
        let target = match to {
            Some(to) if to != from => Some(need_folder(&mut *db, me, to, Level::Edit).await?),
            _ => None,
        };
        let mut all = vec![item.drive];
        all.extend(target.as_ref().map(|target| target.drive));
        all.sort_unstable(); // two that need the same drives never wait for each other
        all.dedup();
        let alone = leaves && (item.is_folder || all.len() > 1) || is_folder(db, me, over).await?;
        Ok::<_, ApiError>((item, target, (all, alone)))
    };
    let mut before = look(&mut *db.acquire().await?).await?.2;
    loop {
        let mut tx = hold(db, &before.0, before.1).await?;
        files::lock(&mut *tx, id).await?;
        let (item, target, now) = look(&mut tx).await?;
        if now == before {
            return Ok((tx, item, target));
        }
        before = now; // somebody else just moved it
    }
}

/// Whether a folder has to go to make place.
async fn is_folder(db: &mut PgConnection, me: &LoggedIn, over: Option<Uuid>) -> ApiResult<bool> {
    match over {
        Some(over) => Ok(need(db, me, over, Level::Edit).await?.is_folder),
        None => Ok(false),
    }
}

/// What is in the way of `item` goes into the trash, in the same transaction: either both happen, or
/// nothing does.
async fn make_place(
    tx: &mut PgConnection,
    me: &LoggedIn,
    item: &Node,
    over: Option<Uuid>,
) -> ApiResult<()> {
    let Some(old) = over else { return Ok(()) };
    files::lock(&mut *tx, old).await?;
    let old = need(&mut *tx, me, old, Level::Edit).await?;
    if files::is_inside(&mut *tx, item.id, old.id).await?
        || files::is_inside(&mut *tx, old.id, item.id).await?
    {
        return Err(ApiError::conflict("Nothing can take the place of itself."));
    }
    throw_in(tx, me, &old).await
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
/// enough that somebody shared one file in it with me. Out of the whole drive, it takes even more.
pub async fn must_take_from(
    db: impl PgExecutor<'_>,
    me: &LoggedIn,
    folder: Uuid,
    level: Level,
) -> ApiResult<()> {
    let folder = files::find(db, me.session.person, folder).await?;
    folder.is_some_and(|folder| folder.level >= level).then_some(()).ok_or_else(too_little)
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

pub fn taken() -> ApiError {
    ApiError::conflict("There is already something with this name.")
}

pub fn too_deep() -> String {
    format!("Folders can be at most {DEEPEST} levels deep.")
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Part {
    /// What came as `next` with the part before.
    after: Option<String>,
    /// How many at once, up to 1000.
    #[serde(default = "a_screen_full")]
    most: i64,
}

impl Part {
    pub fn most(&self) -> i64 {
        self.most.clamp(1, 1000)
    }

    /// The last item of the part before.
    pub fn after<After: DeserializeOwned>(&self) -> ApiResult<Option<After>> {
        let Some(text) = &self.after else { return Ok(None) };
        let json = BASE64_URL_SAFE_NO_PAD.decode(text).ok();
        let after = json.and_then(|json| serde_json::from_slice(&json).ok());
        let wrong = || ApiError::bad_request("This list does not go on there.");
        after.map(Some).ok_or_else(wrong)
    }

    /// Cuts a list that has one more than it should, and says where the next part begins.
    pub fn cut<'a, Item, After: Serialize + From<&'a Item>>(
        &self,
        items: &'a mut Vec<Item>,
    ) -> ApiResult<Option<String>> {
        let most = self.most() as usize;
        if items.len() <= most {
            return Ok(None);
        }
        items.truncate(most);
        let Some(last) = items.last() else { return Ok(None) };
        let json = serde_json::to_vec(&After::from(last)).map_err(ApiError::internal)?;
        Ok(Some(BASE64_URL_SAFE_NO_PAD.encode(json)))
    }
}

fn a_screen_full() -> i64 {
    200
}

/// A part of what is in a folder: folders first, both by name.
#[derive(Serialize, ToSchema)]
pub struct Listing {
    level: Level,
    /// The way here from the highest folder that I may open. The last one is this folder.
    pub way: Vec<Above>,
    pub items: Vec<Item>,
    /// If there is more after these: ask for it with this as `after`.
    next: Option<String>,
}

/// Everything in this folder, with the stars of this person.
pub async fn listing(
    db: &Db,
    person: Uuid,
    folder: &Node,
    way: Vec<Above>,
    part: &Part,
) -> ApiResult<Listing> {
    let after = part.after()?.unwrap_or_default();
    let mut items = files::list(db, person, folder.id, &after, part.most() + 1).await?;
    let next = part.cut::<_, After>(&mut items)?;
    Ok(Listing { level: folder.level, way, items, next })
}

#[derive(Serialize, ToSchema)]
struct Folder {
    drive: Uuid,
    /// Everything that changes from now on comes after this place, see `/api/changes`.
    changes: String,
    /// The folder itself, like a list shows it. The top folder of a drive is in none.
    itself: Option<Found>,
    #[serde(flatten)]
    listing: Listing,
}

/// What is in a folder.
#[get("/api/folders/{id}")]
async fn open_folder(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(part): Query<Part>,
) -> ApiResult<Json<Folder>> {
    let folder = need_folder(&db, &me, id, Level::View).await?;
    let changes = changes::end(&db).await?.to_string(); // before the list, so nothing is missed
    let person = me.session.person;
    let way = files::way_to(&db, person, id).await?;
    let itself = match folder.parent {
        Some(_) => lists::some(&db, person, &[id]).await?.pop(),
        None => None,
    };
    let listing = listing(&db, person, &folder, way, &part).await?;
    Ok(Json(Folder { drive: folder.drive, changes, itself, listing }))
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
    Ok(Json(Added { id: make_folder(&db, &me, id, &new.name).await? }))
}

pub async fn make_folder(db: &Db, me: &LoggedIn, id: Uuid, name: &str) -> ApiResult<Uuid> {
    let name = name::checked(name).ok_or_else(bad_name)?;
    let (mut tx, folder) = hold_folder(db, me, id).await?;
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
    Ok(id)
}

/// Only what should change.
#[derive(Deserialize, ToSchema)]
struct NewPlace {
    name: Option<String>,
    folder: Option<Uuid>,
}

/// Gives a file or folder another name, or puts it into another folder, also in another drive. That
/// takes about five seconds for a folder with 100,000 files.
#[patch("/api/items/{id}", timeout = 600)]
async fn move_item(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(new): Json<NewPlace>,
) -> ApiResult<StatusCode> {
    put_item(&db, &me, id, (new.folder, new.name.as_deref()), None).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// If something has this name there already, it only gives its place away when it is `over`.
pub async fn put_item(
    db: &Db,
    me: &LoggedIn,
    id: Uuid,
    (folder, name): (Option<Uuid>, Option<&str>),
    over: Option<Uuid>,
) -> ApiResult<()> {
    let (mut tx, item, target) = hold_item(db, me, id, folder, over, folder.is_some()).await?;
    let from = item.parent.ok_or_else(top_stays)?;
    let to = target.as_ref().map_or(from, |target| target.id);
    let drive = target.as_ref().map_or(item.drive, |target| target.drive);
    let name = match name {
        Some(name) => name::checked(name).ok_or_else(bad_name)?,
        None => item.name.clone(),
    };
    if to != from {
        let level = if drive == item.drive { Level::Edit } else { Level::Manage };
        must_take_from(&mut *tx, me, from, level).await?;
        must_have_place(&mut tx, &item, from, to).await?;
    }
    make_place(&mut tx, me, &item, over).await?;
    if !files::put(&mut *tx, id, to, &name).await? {
        return Err(taken());
    }
    changes::left(&mut *tx, item.drive, id, from, Kind::Moved).await?;
    if drive != item.drive {
        if moving::to_drive(&mut tx, id, item.drive, drive).await? == Moved::IsKept {
            return Err(is_kept());
        }
        if drives::room(&mut *tx, drive).await?.is_some_and(|room| room < 0) {
            return Err(drive_full());
        }
        changes::add(&mut *tx, drive, &[id], Kind::Moved).await?;
    }
    if to != from {
        let detail = json!({ "name": name, "from": from, "to": to, "toDrive": drive });
        actions::add_about(&mut *tx, me.who(), What::Moved, &item, detail).await?;
    }
    if name != item.name {
        let detail = json!({ "from": item.name, "to": name });
        actions::add_about(&mut *tx, me.who(), What::Renamed, &item, detail).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[derive(Deserialize, ToSchema)]
struct CopyInto {
    folder: Uuid,
}

#[derive(Serialize, ToSchema)]
struct Copied {
    id: Uuid,
    /// The name can have a number now, if it was taken.
    name: String,
}

/// Copies a file or folder into a folder, which can be the one it is in. Of files only the newest
/// version. A folder with 100,000 files takes about ten seconds.
#[post("/api/items/{id}/copy", timeout = 600)]
async fn copy_item(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(into): Json<CopyInto>,
) -> ApiResult<Json<Copied>> {
    let (id, name) = copy_into(&db, &me, id, (into.folder, None), None).await?;
    Ok(Json(Copied { id, name }))
}

/// With a name, the copy gets exactly that one or none. Otherwise it keeps its own, with a number if
/// that is taken.
pub async fn copy_into(
    db: &Db,
    me: &LoggedIn,
    id: Uuid,
    (folder, exactly): (Uuid, Option<&str>),
    over: Option<Uuid>,
) -> ApiResult<(Uuid, String)> {
    let exactly = exactly.map(|name| name::checked(name).ok_or_else(bad_name)).transpose()?;
    let look = async |db: &mut PgConnection| {
        let item = need(&mut *db, me, id, Level::View).await?;
        item.parent.ok_or_else(top_stays)?;
        let folder = need_folder(&mut *db, me, folder, Level::Edit).await?;
        let mut both = vec![item.drive, folder.drive];
        both.sort_unstable(); // as everywhere, so nobody waits for each other
        both.dedup();
        let alone = is_folder(db, me, over).await?;
        Ok::<_, ApiError>((item, folder, (both, alone)))
    };
    let mut before = look(&mut *db.acquire().await?).await?.2;
    for _ in 0..10 {
        let mut tx = hold(db, &before.0, before.1).await?;
        let (item, folder, now) = look(&mut tx).await?;
        if now != before {
            before = now; // somebody just moved one of them to another drive
            continue;
        }
        must_fit(&mut tx, &item, folder.id).await?;
        make_place(&mut tx, me, &item, over).await?;
        let name = match &exactly {
            Some(name) => name.clone(),
            None => free_name(&mut tx, folder.id, &item.name, |_| false).await?,
        };
        let new = match moving::copy(&mut tx, me.session.person, &item, &folder, &name).await? {
            moving::Copied::As(new) => new,
            moving::Copied::NameIsTaken if exactly.is_some() => return Err(taken()),
            // Another one with this name came at the same moment.
            moving::Copied::NameIsTaken => continue,
            moving::Copied::TooMany => {
                let text = "There is too much in this folder to copy it at once.";
                return Err(ApiError::conflict(text));
            }
        };
        if folder.drive != item.drive
            && drives::room(&mut *tx, folder.drive).await?.is_some_and(|room| room < 0)
        {
            return Err(drive_full());
        }
        changes::add(&mut *tx, folder.drive, &[new], Kind::Saved).await?;
        let node = Node { id: new, name: name.clone(), ..folder };
        let detail = json!({ "name": name, "from": item.id });
        actions::add_about(&mut *tx, me.who(), What::Copied, &node, detail).await?;
        tx.commit().await?;
        return Ok((new, name));
    }
    Err(taken())
}

/// A folder can be nearly everywhere, but not inside itself, not too deep, and not away from where
/// it is kept.
async fn must_have_place(
    tx: &mut PgConnection,
    item: &Node,
    from: Uuid,
    to: Uuid,
) -> ApiResult<()> {
    if keeps::is_lost(&mut *tx, from, to).await? {
        return Err(is_kept());
    }
    must_fit(tx, item, to).await
}

/// Neither inside itself nor too deep.
async fn must_fit(tx: &mut PgConnection, item: &Node, to: Uuid) -> ApiResult<()> {
    if !item.is_folder {
        return Ok(());
    }
    if files::is_inside(&mut *tx, to, item.id).await? {
        return Err(ApiError::conflict("A folder cannot be inside itself."));
    }
    let (above, below) = (files::depth(&mut *tx, to).await?, files::height(tx, item.id).await?);
    let fits = above + 1 + below <= DEEPEST;
    fits.then_some(()).ok_or_else(|| ApiError::conflict(too_deep()))
}

pub fn is_kept() -> ApiError {
    ApiError::conflict("An admin decided that this must be kept, so it stays where it is.")
}

pub fn drive_full() -> ApiError {
    ApiError::new(StatusCode::INSUFFICIENT_STORAGE, "This drive is full.")
}
