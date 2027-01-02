//! Puts files whose bytes are on the disk into the tables: all files of one upload together, in one
//! step. After that they are saved, and only then anybody is told so.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{self, ErrorKind};
use std::iter;

use axkit::prelude::*;
use raff_core::disk::{Content, Disk};
use raff_core::name::numbered;
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, DEEPEST, Node};
use raff_db::saving::{self, Arriving, Contents, Existing, Files, IfExists};
use raff_db::{Db, Error, PgConnection, PgExecutor, drives, network, trash, uploads, versions};
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{drive_full, gone, hold_folder, hold_item, must_take_from, need, too_deep};
use crate::scanning::Scanning;

/// A file whose bytes are on the disk.
#[derive(Debug)]
pub struct New {
    /// The folders it is in, below the one it was uploaded to. They are made if they are missing.
    pub folders: Vec<String>,
    pub name: String,
    pub changed_at: Option<OffsetDateTime>,
    pub if_exists: IfExists,
    pub content: Content,
}

/// What became of one file.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct Outcome {
    /// It is saved, and this is its ID. Nothing if there is a problem, or if it was skipped because
    /// another file has its name.
    pub id: Option<Uuid>,
    /// The name it has now.
    pub name: String,
    /// Why it is not saved.
    #[serde(serialize_with = "crate::languages::said")]
    pub problem: Option<String>,
}

impl Outcome {
    pub fn problem(name: String, problem: &str) -> Self {
        Self { id: None, name, problem: Some(problem.into()) }
    }
}

/// A file on the disk, complete and confirmed.
#[derive(Debug, Clone, Copy)]
pub struct Arrived<'a> {
    pub on_disk: &'a Arriving,
    pub bytes: u64,
    /// Is it a big upload, alone in its file? Then nothing about its name can be a problem any more.
    pub upload: Option<Uuid>,
}

/// Saves all of them. If this fails, the file on the disk is not needed any more and goes away too.
pub async fn save(
    db: &Db,
    disk: &Disk,
    me: &LoggedIn,
    folder: Uuid,
    arrived: Arrived<'_>,
    files: &[New],
) -> ApiResult<Vec<Outcome>> {
    for _ in 0..10 {
        let (mut tx, folder) = hold_folder(db, me, folder).await?;
        let step = Step { tx: &mut tx, me, folder, arrived };
        match step.save(files).await {
            Ok(Some((outcomes, is_needed))) => {
                tx.commit().await?;
                if !is_needed {
                    forget(db, disk, arrived.on_disk).await;
                }
                return Ok(outcomes);
            }
            // Somebody saved a file with the same name at the same moment.
            Ok(None) => {}
            Err(error) if raff_db::is_worth_another_try(&error) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "Too many changes at once. Try again."))
}

/// Saves the next version of one file, and says its id. Whoever may change only this file may do that
/// too. With `after`, only if that one is still the newest: then nobody writes over what they never saw.
pub async fn save_version(
    db: &Db,
    disk: &Disk,
    me: &LoggedIn,
    id: Uuid,
    after: Option<Uuid>,
    (arrived, content, changed_at): (Arrived<'_>, &Content, Option<OffsetDateTime>),
) -> ApiResult<Uuid> {
    let (mut tx, file, _) = hold_item(db, me, id, None, None, false).await?;
    if let Some(after) = after {
        let (newest, hash) = versions::newest(&mut *tx, id).await?.ok_or_else(gone)?;
        // They sent it before, and only the answer never came.
        if newest != after && hash == content.hash {
            drop(tx);
            forget(db, disk, arrived.on_disk).await;
            return Ok(newest);
        }
        if newest != after {
            let text = "Somebody else saved this file in the meantime.";
            return Err(ApiError::new(StatusCode::CONFLICT, text));
        }
    }
    let (person, drive, new) = (me.session.person, file.drive, Uuid::now_v7());
    let mut files = Files {
        ids: vec![id],
        versions: vec![new],
        hashes: vec![content.hash],
        bytes: vec![content.bytes.cast_signed()],
        changed_at: vec![changed_at],
        ..Files::default()
    };
    let contents = BTreeMap::from([(content.hash, content)]);
    let mut step = Step { tx: &mut tx, me, folder: file, arrived };
    let is_needed = step.contents(&contents, [&mut files, &mut Files::default()]).await?;
    saving::replace(&mut *tx, person, &files).await?;
    saving::add_versions(&mut *tx, person, &files).await?;
    changes::add(&mut *tx, drive, &files.ids, Kind::Saved).await?;
    actions::add_all(&mut *tx, me.who(), What::FileSaved, drive, &files.ids).await?;
    if is_needed {
        saving::finish(&mut tx, arrived.on_disk.id, arrived.bytes.cast_signed()).await?;
    }
    tx.commit().await?;
    if !is_needed {
        forget(db, disk, arrived.on_disk).await;
    }
    Ok(new)
}

/// An older version of a file, whose bytes are on the disk.
#[derive(Debug)]
pub struct Old {
    pub file: Uuid,
    pub changed_at: OffsetDateTime,
    pub content: Content,
}

/// Saves older versions of files in this folder, from before they came into Raff. Says how many are new.
pub async fn save_old(
    db: &Db,
    disk: &Disk,
    me: &LoggedIn,
    folder: Uuid,
    arrived: Arrived<'_>,
    old: &[Old],
) -> ApiResult<usize> {
    let (mut tx, folder) = hold_folder(db, me, folder).await?;
    let drive = folder.drive;
    let contents = old.iter().map(|old| (old.content.hash, &old.content)).collect();
    let mut files = Files {
        ids: old.iter().map(|old| old.file).collect(),
        versions: old.iter().map(|_| Uuid::now_v7()).collect(),
        hashes: old.iter().map(|old| old.content.hash).collect(),
        changed_at: old.iter().map(|old| Some(old.changed_at)).collect(),
        ..Files::default()
    };
    let mut step = Step { tx: &mut tx, me, folder, arrived };
    let is_needed = step.contents(&contents, [&mut files, &mut Files::default()]).await?;
    let count = versions::add_old(&mut *tx, me.session.person, &files).await?;
    changes::add(&mut *tx, drive, &files.ids, Kind::Saved).await?;
    if is_needed {
        saving::finish(&mut tx, arrived.on_disk.id, arrived.bytes.cast_signed()).await?;
    }
    tx.commit().await?;
    if !is_needed {
        forget(db, disk, arrived.on_disk).await;
    }
    Ok(usize::try_from(count).unwrap_or(0))
}

/// The newest version of `new` becomes the newest version of `old`, a file in the same drive, with
/// the date it has. If it `moves`, then `new` itself is gone, or in the trash if it has older versions.
pub async fn replace_with(
    db: &Db,
    scanning: &Scanning,
    me: &LoggedIn,
    old: Uuid,
    (new, changed_at, moves): (Uuid, OffsetDateTime, bool),
    days: i32,
) -> ApiResult<()> {
    let (mut tx, new, old) = if moves {
        let to = files::find(db, me.session.person, old).await?.ok_or_else(gone)?.parent;
        let (mut tx, new, _) = hold_item(db, me, new, to, None, true).await?;
        files::lock(&mut *tx, old).await?;
        let old = need(&mut *tx, me, old, Level::Edit).await?;
        (tx, new, old)
    } else {
        let (mut tx, old, _) = hold_item(db, me, old, None, None, false).await?;
        let new = need(&mut *tx, me, new, Level::View).await?;
        (tx, new, old)
    };
    if old.drive != new.drive || old.id == new.id {
        return Err(gone());
    }
    let person = me.session.person;
    let content = files::content(&mut *tx, person, new.id, None, days).await?.ok_or_else(gone)?;
    // The new version is from me, so it opens at once for me. That must not be a way around the scan.
    scanning.may_open(&content)?;
    let (_, before) = versions::newest(&mut *tx, old.id).await?.ok_or_else(gone)?;
    if before == content.hash {
        network::changed_at(&mut *tx, old.id, changed_at).await?;
    } else {
        let files = Files {
            ids: vec![old.id],
            versions: vec![Uuid::now_v7()],
            contents: vec![content.id],
            bytes: vec![content.bytes],
            changed_at: vec![Some(changed_at)],
            ..Files::default()
        };
        saving::replace(&mut *tx, person, &files).await?;
        saving::add_versions(&mut *tx, person, &files).await?;
        actions::add_all(&mut *tx, me.who(), What::FileSaved, old.drive, &[old.id]).await?;
    }
    changes::add(&mut *tx, old.drive, &[old.id], Kind::Saved).await?;
    if moves {
        let from = new.parent.ok_or_else(gone)?;
        must_take_from(&mut *tx, me, from, Level::Edit).await?;
        // Many programs begin with an empty file. Nobody needs that one back.
        let versions = versions::list(&mut *tx, new.id, days).await?;
        let is_new = versions.iter().skip(1).all(|version| version.bytes == 0);
        trash::add(&mut *tx, new.id, person).await?;
        if is_new {
            trash::end(&mut *tx, new.id).await?;
        }
        changes::left(&mut *tx, new.drive, new.id, from, Kind::Trashed).await?;
    }
    Ok(tx.commit().await?)
}

/// Makes these folders below this one, with all above them, if they are missing. Says how many are
/// new, and for each one that cannot be there why.
pub async fn save_folders(
    db: &Db,
    me: &LoggedIn,
    folder: Uuid,
    ways: &[Vec<String>],
) -> ApiResult<(usize, Vec<(usize, String)>)> {
    let (mut tx, folder) = hold_folder(db, me, folder).await?;
    let room = room_below(&mut tx, folder.id).await?;
    let possible = ways.iter().map(Vec::as_slice).filter(|way| way.len() <= room).collect();
    let (found, new) = make_folders(&mut tx, me, &folder, possible).await?;
    let missing = ways.iter().enumerate().filter(|(_, way)| !found.contains_key(way.as_slice()));
    let why = |way: &[String]| match way.len() > room {
        true => too_deep(),
        false => "There is a file where this folder should be.".into(),
    };
    let missing = missing.map(|(at, way)| (at, why(way))).collect();
    tx.commit().await?;
    Ok((new, missing))
}

/// Says no before the bytes come, not after.
pub async fn must_fit(
    db: impl PgExecutor<'_>,
    disk: &Disk,
    drive: Uuid,
    bytes: u64,
) -> ApiResult<()> {
    if drives::room(db, drive).await?.is_some_and(|room| room < bytes.cast_signed()) {
        return Err(drive_full());
    }
    must_fit_on(disk, bytes)
}

pub fn must_fit_on(disk: &Disk, bytes: u64) -> ApiResult<()> {
    if disk.has_room(bytes)? { Ok(()) } else { Err(disk_error(ErrorKind::StorageFull.into())) }
}

/// Something went wrong while writing. Most of the time the disk is full.
pub fn disk_error(error: io::Error) -> ApiError {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            let text = "The server is full. Please tell your admin.";
            ApiError::new(StatusCode::INSUFFICIENT_STORAGE, text)
        }
        _ => error.into(),
    }
}

/// Deletes a file from the disk that never became one. The database forgets it only if that works.
/// Otherwise, or if Raff ends right here, it is cleaned up later.
pub async fn forget(db: &Db, disk: &Disk, arriving: &Arriving) {
    let forget = async {
        let mut tx = db.begin().await?;
        if saving::give_up(&mut *tx, arriving.id).await? {
            disk.remove(&arriving.path).await.map_err(Error::Io)?;
        }
        tx.commit().await
    };
    if let Err(error) = forget.await {
        tracing::warn!(%error, path = arriving.path, "cannot delete a file that nobody needs");
    }
}

/// One try, in one transaction.
struct Step<'a> {
    tx: &'a mut PgConnection,
    me: &'a LoggedIn,
    folder: Node,
    arrived: Arrived<'a>,
}

impl Step<'_> {
    /// Also says whether anybody needs the new file on the disk. Nobody does if the drive has all of
    /// it already. Nothing at all if somebody else was faster: then it starts again.
    async fn save(mut self, files: &[New]) -> Result<Option<(Vec<Outcome>, bool)>, Error> {
        let mut outcomes: Vec<_> = files
            .iter()
            .map(|file| Outcome { name: file.name.clone(), ..Outcome::default() })
            .collect();
        let folders = self.folders(files, &mut outcomes).await?;
        let (mut new, mut newer) = (Files::default(), Files::default());
        let mut contents = BTreeMap::new();
        let mut names = HashSet::new();
        let existing = self.existing(files, &folders).await?;

        for (file, outcome) in files.iter().zip(&mut outcomes) {
            let place = folders.get(file.folders.as_slice()).copied();
            let there = place.and_then(|folder| existing.get(&(folder, file.name.as_str())));
            let is_folder = there.is_some_and(|there| there.is_folder);
            // After hours of waiting nobody wants to hear that the name is taken.
            let any_name = self.arrived.upload.is_some() && (place.is_none() || is_folder);
            let Some(folder) = place.or(any_name.then_some(self.folder.id)) else {
                let no_folder = || "There is a file where its folder should be.".into();
                outcome.problem.get_or_insert_with(no_folder);
                continue;
            };
            let is_twice = names.contains(&(folder, file.name.clone()));
            let (into, id) = match there {
                _ if any_name || file.if_exists == IfExists::KeepBoth => {
                    if there.is_some() || is_twice || any_name {
                        // It comes again, because the answer to the first time got lost.
                        if let Some((id, name)) = self.same(folder, file).await? {
                            (outcome.id, outcome.name) = (Some(id), name);
                            continue;
                        }
                        let is_new = |name: &str| names.contains(&(folder, name.to_owned()));
                        outcome.name = free_name(self.tx, folder, &file.name, is_new).await?;
                    }
                    (&mut new, Uuid::now_v7())
                }
                _ if is_twice => {
                    outcome.problem = Some("There is another file with this name.".into());
                    continue;
                }
                Some(there) if there.is_folder => {
                    outcome.problem = Some("There is a folder with this name.".into());
                    continue;
                }
                Some(there) if there.hash.as_deref() == Some(&file.content.hash) => {
                    outcome.id = Some(there.id);
                    if there.is_damaged {
                        contents.insert(file.content.hash, &file.content); // now it is good again
                    }
                    continue;
                }
                Some(_) if file.if_exists == IfExists::Skip => continue,
                Some(there) => (&mut newer, there.id),
                None => (&mut new, Uuid::now_v7()),
            };
            names.insert((folder, outcome.name.clone()));
            outcome.id = Some(id);
            into.ids.push(id);
            into.folders.push(folder);
            into.names.push(outcome.name.clone());
            into.versions.push(Uuid::now_v7());
            into.bytes.push(file.content.bytes.cast_signed());
            into.changed_at.push(file.changed_at);
            into.hashes.push(file.content.hash);
            contents.insert(file.content.hash, &file.content);
        }

        let is_needed = self.contents(&contents, [&mut new, &mut newer]).await?;
        let (person, drive) = (self.me.session.person, self.folder.drive);
        if !saving::add_files(&mut *self.tx, drive, person, &new).await? {
            return Ok(None);
        }
        saving::replace(&mut *self.tx, person, &newer).await?;
        for (files, what) in [(&new, What::FileAdded), (&newer, What::FileSaved)] {
            saving::add_versions(&mut *self.tx, person, files).await?;
            changes::add(&mut *self.tx, drive, &files.ids, Kind::Saved).await?;
            let who = self.me.who();
            actions::add_all(&mut *self.tx, who, what, drive, &files.ids).await?;
        }
        if is_needed {
            let bytes = self.arrived.bytes.cast_signed();
            saving::finish(&mut *self.tx, self.arrived.on_disk.id, bytes).await?;
        }
        if let (Some(upload), Some(file)) = (self.arrived.upload, outcomes.first()) {
            uploads::done(&mut *self.tx, upload, file.id).await?;
        }
        Ok(Some((outcomes, is_needed)))
    }

    /// The ID of every folder that these files are in. The missing ones are made.
    async fn folders<'f>(
        &mut self,
        files: &'f [New],
        outcomes: &mut [Outcome],
    ) -> Result<HashMap<&'f [String], Uuid>, Error> {
        let room = room_below(self.tx, self.folder.id).await?;
        let mut ways = BTreeSet::new();
        for (file, outcome) in files.iter().zip(outcomes) {
            if file.folders.len() > room {
                outcome.problem = Some(too_deep());
            } else {
                ways.insert(file.folders.as_slice());
            }
        }
        Ok(make_folders(self.tx, self.me, &self.folder, ways).await?.0)
    }

    /// What is there already with the names of these files.
    async fn existing<'f>(
        &mut self,
        files: &'f [New],
        folders: &HashMap<&[String], Uuid>,
    ) -> Result<HashMap<(Uuid, &'f str), Existing>, Error> {
        let places = files
            .iter()
            .filter_map(|file| Some((*folders.get(file.folders.as_slice())?, file.name.as_str())));
        let places: Vec<_> = places.collect::<BTreeSet<_>>().into_iter().collect();
        let (above, names): (Vec<_>, Vec<_>) =
            places.iter().map(|&(folder, name)| (folder, name.to_owned())).unzip();
        let existing = saving::existing(&mut *self.tx, &above, &names).await?.into_iter();
        let place = |at: i64| places.get(usize::try_from(at - 1).ok()?).copied();
        Ok(existing.filter_map(|there| Some((place(there.at)?, there))).collect())
    }

    /// The same file, saved before under its name or with a number after it.
    async fn same(&mut self, folder: Uuid, file: &New) -> Result<Option<(Uuid, String)>, Error> {
        let numbers = (2..50).map(|number| numbered(&file.name, number));
        let names: Vec<_> = iter::once(file.name.clone()).chain(numbers).collect();
        let there = saving::existing(&mut *self.tx, &vec![folder; names.len()], &names).await?;
        let mut there = there.into_iter();
        let same = there
            .find(|there| !there.is_damaged && there.hash.as_deref() == Some(&file.content.hash));
        Ok(same.and_then(|same| {
            let at = usize::try_from(same.at - 1).ok()?;
            Some((same.id, names.into_iter().nth(at)?))
        }))
    }

    /// Saves the bytes, and fills in for each file which ones it has. Says whether any of them are in
    /// the new file on the disk.
    async fn contents(
        &mut self,
        contents: &BTreeMap<[u8; 32], &Content>,
        files: [&mut Files; 2],
    ) -> Result<bool, Error> {
        let mut columns = Contents::default();
        for content in contents.values() {
            columns.hashes.push(content.hash.into());
            columns.bytes.push(content.bytes.cast_signed());
            columns.positions.push(content.position.cast_signed());
        }
        let drive = self.folder.drive;
        let saved =
            saving::add_contents(&mut *self.tx, drive, self.arrived.on_disk.id, &columns).await?;
        let new = saved.iter().filter(|content| content.is_new);
        let bytes = new.map(|content| content.bytes).sum();
        if bytes > 0 {
            saving::use_space(&mut *self.tx, drive, bytes).await?;
        }
        let ids: HashMap<_, _> =
            saved.iter().map(|content| (content.hash.as_slice(), content.id)).collect();
        for files in files {
            files.contents =
                files.hashes.iter().filter_map(|hash| ids.get(hash.as_slice()).copied()).collect();
        }
        Ok(saved.iter().any(|content| content.is_here))
    }
}

/// So many levels of folders can still be below this one.
async fn room_below(db: &mut PgConnection, folder: Uuid) -> Result<usize, Error> {
    Ok(usize::try_from(DEEPEST - files::depth(db, folder).await?).unwrap_or(0))
}

/// The ID of each of these folders below `top`, and how many of them are new, because the missing
/// ones are made. Nothing for those that cannot be there.
async fn make_folders<'f>(
    db: &mut PgConnection,
    me: &LoggedIn,
    top: &Node,
    ways: BTreeSet<&'f [String]>,
) -> Result<(HashMap<&'f [String], Uuid>, usize), Error> {
    let mut found = HashMap::from([(&[][..], top.id)]);
    let mut count = 0;
    let deepest = ways.iter().map(|way| way.len()).max().unwrap_or(0);
    for depth in 1..=deepest {
        // Always in the same order, so that two uploads do not wait for each other.
        let here: BTreeSet<_> = ways.iter().filter_map(|way| way.get(..depth)).collect();
        let (mut ways, mut above, mut names) = (Vec::new(), Vec::new(), Vec::new());
        for way in here {
            if let Some((name, before)) = way.split_last()
                && let Some(&parent) = found.get(before)
            {
                ways.push(way);
                above.push(parent);
                names.push(name.clone());
            }
        }
        let mut there = saving::folders(&mut *db, &above, &names).await?;
        if there.len() < ways.len() {
            let new =
                saving::add_folders(&mut *db, top.drive, me.session.person, &above, &names).await?;
            changes::add(&mut *db, top.drive, &new, Kind::Saved).await?;
            actions::add_all(&mut *db, me.who(), What::FolderAdded, top.drive, &new).await?;
            count += new.len();
            there = saving::folders(&mut *db, &above, &names).await?;
        }
        for folder in there.into_iter().filter(|there| there.is_folder) {
            let at = usize::try_from(folder.at - 1).unwrap_or(usize::MAX);
            if let Some(way) = ways.get(at) {
                found.insert(way, folder.id);
            }
        }
    }
    Ok((found, count))
}

/// The name itself, "Boat (2).jpg", or with the first number that is free.
pub async fn free_name(
    db: &mut PgConnection,
    folder: Uuid,
    name: &str,
    is_taken_too: impl Fn(&str) -> bool,
) -> Result<String, Error> {
    let mut some = vec![name.to_owned()];
    let mut first = 2;
    loop {
        let taken = saving::taken(&mut *db, folder, &some).await?;
        let mut free = some.into_iter().filter(|name| !taken.contains(name) && !is_taken_too(name));
        if let Some(free) = free.next() {
            return Ok(free);
        }
        some = (first..first + 50).map(|number| numbered(name, number)).collect();
        first += 50;
    }
}
