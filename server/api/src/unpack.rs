//! Unpacks a zip into a new folder beside it. The files are saved a few at a time, and show up while
//! the others are still on their way.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

use axkit::prelude::*;
use raff_core::disk::{Content, Disk, Fingerprint, Pack};
use raff_core::name;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, DEEPEST, Node};
use raff_db::saving::{self, Arriving, IfExists};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{OffsetDateTime, serde::rfc3339};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, hold_folder, need, need_folder, too_deep, top_stays};
use crate::films::Player;
use crate::inside::{Zipped, cannot};
use crate::saving::{
    Arrived, New, Outcome, disk_error, forget, free_name, must_fit, save, save_folders,
};
use crate::scanning::Scanning;
use crate::trash::KeepDays;

/// Smaller files go into one file on the disk together, so the disk has to confirm only once.
const SMALL: u64 = 1024 * 1024;
const TOGETHER: u64 = 32 * 1024 * 1024;
const MOST: usize = 1000;
/// A zip can have the same name again and again. So many of them get a number.
const SAME: u32 = 50;
/// So many problems are told one by one, and the others only counted.
const PROBLEMS: usize = 100;

#[derive(Debug, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Unpacked {
    /// The new folder. Nothing if there was nothing good in the zip.
    id: Option<Uuid>,
    /// It has a number if there was a folder with its name.
    name: String,
    /// So many files are saved.
    files: usize,
    /// So many are not.
    failed: usize,
    /// The first 100 of those.
    problems: Vec<Problem>,
    /// Why it stopped before the end.
    #[serde(serialize_with = "crate::languages::said")]
    stopped: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
struct Problem {
    /// Where it is in the zip.
    path: String,
    #[serde(serialize_with = "crate::languages::said")]
    why: String,
}

/// Unpacks a zip into a new folder beside it. That goes on if the connection breaks.
#[post("/api/files/{id}/unpack", timeout = none)]
async fn unpack(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Unpacked>> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let file = need(&db, &me, id, Level::View).await?;
    let parent = file.parent.ok_or_else(top_stays)?;
    let parent = need_folder(&db, &me, parent, Level::Edit).await?;
    if files::depth(&db, parent.id).await? >= DEEPEST {
        return Err(ApiError::conflict(too_deep()));
    }
    let person = me.session.person;
    let content = files::content(&db, person, id, None, days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    let mut zip = player.zip((person, None), &content, &["all"]).await?;
    let Whole { folder, bytes } = zip.line().await?.ok_or_else(cannot)?;
    let disk = player.disk;
    must_fit(&db, &disk, parent.drive, bytes).await?;
    let name = folder.and_then(|folder| name::checked(&folder));
    let name = name.unwrap_or_else(|| name::split(&file.name).0.to_owned());
    let done = Unpacked { name, ..Unpacked::default() };
    let work = Work {
        db,
        disk,
        me,
        parent,
        zip,
        done,
        together: None,
        folders: Vec::new(),
        names: HashMap::new(),
        hasher: RandomState::new(),
    };
    let done = tokio::spawn(work.run()).await;
    Ok(Json(done.map_err(ApiError::internal)??))
}

/// What the helper says first.
#[derive(Deserialize)]
struct Whole {
    folder: Option<String>,
    bytes: u64,
}

/// What it says before each file and folder.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    path: Vec<String>,
    is_folder: bool,
    is_locked: bool,
    is_link: bool,
    bytes: u64,
    #[serde(with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
}

struct Work {
    db: Db,
    disk: Disk,
    me: LoggedIn,
    parent: Node,
    zip: Zipped,
    done: Unpacked,
    together: Option<Together>,
    /// Those of the zip, because some can be empty.
    folders: Vec<Vec<String>>,
    /// How often each name came. Half a million of them need no room this way.
    names: HashMap<u64, u32>,
    hasher: RandomState,
}

/// Small files that go into one file on the disk.
struct Together {
    on_disk: Arriving,
    pack: Pack,
    bytes: u64,
    files: Vec<New>,
}

impl Work {
    async fn run(mut self) -> ApiResult<Unpacked> {
        let mut result = self.all().await;
        if result.is_ok() && !self.zip.is_done().await {
            result = Err(cannot());
        }
        if let Some(Together { on_disk, .. }) = self.together.take() {
            forget(&self.db, &self.disk, &on_disk).await;
        }
        match result {
            // What is there already stays, and they hear why there is not more.
            Err(error) if self.done.id.is_some() => self.done.stopped = Some(error.message),
            result => result?,
        }
        Ok(self.done)
    }

    async fn all(&mut self) -> ApiResult<()> {
        while let Some(entry) = self.zip.line::<Entry>().await? {
            let names: Option<Vec<_>> = entry.path.iter().map(|it| name::checked(it)).collect();
            let problem = match entry {
                _ if names.is_none() => Some("No file can have this name."),
                Entry { is_locked: true, .. } => Some("It is locked with a password."),
                Entry { is_link: true, .. } => Some("It only leads to another file."),
                _ if !entry.is_folder && self.count(&names) > SAME => {
                    Some("Too many files in the zip have this name.")
                }
                _ => None,
            };
            if entry.is_folder && problem.is_none() {
                self.folders.extend(names);
                continue;
            }
            // Its bytes come in any case, unless the helper cannot have them.
            let has_bytes = !entry.is_folder && !entry.is_locked && !entry.is_link;
            let content = if has_bytes { self.read(&entry).await? } else { None };
            let names = names.unwrap_or_default();
            match (problem, content, names.split_last()) {
                (None, Some((content, alone)), Some((name, folders))) => {
                    let new = New {
                        folders: folders.to_vec(),
                        name: name.clone(),
                        changed_at: entry.changed_at,
                        if_exists: IfExists::KeepBoth,
                        content,
                    };
                    match (alone, &mut self.together) {
                        (Some(on_disk), _) => {
                            let bytes = new.content.bytes;
                            self.save(&on_disk, bytes, &[new]).await?;
                        }
                        (None, Some(together)) => together.files.push(new),
                        (None, None) => {}
                    }
                }
                (problem, content, _) => {
                    if let Some((_, Some(on_disk))) = content {
                        forget(&self.db, &self.disk, &on_disk).await;
                    }
                    self.fail(&entry.path, problem.unwrap_or("It is damaged."));
                }
            }
            if self.together.as_ref().is_some_and(Together::is_full) {
                self.save_together().await?;
            }
        }
        self.save_together().await?;
        let folder = self.folder().await?;
        for some in std::mem::take(&mut self.folders).chunks(MOST) {
            let (_, missing) = save_folders(&self.db, &self.me, folder, some).await?;
            for (path, why) in missing.iter().filter_map(|(at, why)| Some((some.get(*at)?, why))) {
                self.fail(path, why);
            }
        }
        Ok(())
    }

    /// Writes the bytes of one file to the disk. A big one gets a file of its own there. Nothing if it
    /// is broken.
    async fn read(&mut self, entry: &Entry) -> ApiResult<Option<(Content, Option<Arriving>)>> {
        if entry.bytes > SMALL {
            let on_disk = saving::begin(&self.db, "").await?;
            let content = self.read_alone(&on_disk).await;
            if !matches!(content, Ok(Some(_))) {
                forget(&self.db, &self.disk, &on_disk).await;
            }
            return Ok(content?.map(|content| (content, Some(on_disk))));
        }
        let mut together = match self.together.take() {
            Some(together) => together,
            None => {
                let on_disk = saving::begin(&self.db, ".tar").await?;
                let writer = self.disk.create(&on_disk.path).await.map_err(disk_error)?;
                Together { on_disk, pack: Pack::new(writer), bytes: 0, files: Vec::new() }
            }
        };
        together.bytes += entry.bytes;
        let Together { pack, .. } = &mut self.together.insert(together);
        let mut piece = Vec::new();
        let is_good = loop {
            if let Some(is_good) = self.zip.piece(&mut piece).await? {
                break is_good;
            }
            pack.write(&piece).await.map_err(disk_error)?;
        };
        let content = pack.end_file().await.map_err(disk_error)?;
        Ok(is_good.then_some((content, None)))
    }

    async fn read_alone(&mut self, on_disk: &Arriving) -> ApiResult<Option<Content>> {
        let mut writer = self.disk.create(&on_disk.path).await.map_err(disk_error)?;
        let (mut fingerprint, mut piece) = (Fingerprint::default(), Vec::new());
        loop {
            match self.zip.piece(&mut piece).await? {
                Some(false) => return Ok(None),
                Some(true) => break,
                None => {
                    fingerprint.add(&piece);
                    writer.write(&piece).await.map_err(disk_error)?;
                }
            }
        }
        writer.confirm().await.map_err(disk_error)?;
        Ok(Some(Content { hash: fingerprint.finish(), bytes: writer.bytes(), position: 0 }))
    }

    async fn save_together(&mut self) -> ApiResult<()> {
        let Some(Together { on_disk, pack, files, .. }) = self.together.take() else {
            return Ok(());
        };
        if files.is_empty() {
            forget(&self.db, &self.disk, &on_disk).await;
            return Ok(());
        }
        match pack.confirm().await {
            Ok(bytes) => self.save(&on_disk, bytes, &files).await,
            Err(error) => {
                forget(&self.db, &self.disk, &on_disk).await;
                Err(disk_error(error))
            }
        }
    }

    async fn save(&mut self, on_disk: &Arriving, bytes: u64, files: &[New]) -> ApiResult<()> {
        let saved = async {
            let folder = self.folder().await?;
            let arrived = Arrived { on_disk, bytes, upload: None };
            save(&self.db, &self.disk, &self.me, folder, arrived, files).await
        };
        let saved = saved.await;
        if saved.is_err() {
            forget(&self.db, &self.disk, on_disk).await;
        }
        for (file, Outcome { problem, .. }) in files.iter().zip(saved?) {
            match problem {
                None => self.done.files += 1,
                Some(why) => {
                    let path = [&*file.folders, std::slice::from_ref(&file.name)].concat();
                    self.fail(&path, &why);
                }
            }
        }
        Ok(())
    }

    /// The new folder. It is only made when there is something for it.
    async fn folder(&mut self) -> ApiResult<Uuid> {
        loop {
            if let Some(id) = self.done.id {
                return Ok(id);
            }
            let (mut tx, parent) = hold_folder(&self.db, &self.me, self.parent.id).await?;
            let name = free_name(&mut tx, parent.id, &self.done.name, |_| false).await?;
            let person = self.me.session.person;
            // Another one with this name can come at the same moment.
            self.done.id = files::add_folder(&mut *tx, &parent, &name, person).await?;
            if let Some(id) = self.done.id {
                changes::add(&mut *tx, parent.drive, &[id], Kind::Saved).await?;
                let new = Node { id, ..parent };
                let detail = json!({ "name": name });
                let who = self.me.who();
                actions::add_about(&mut *tx, who, What::FolderAdded, &new, detail).await?;
                self.done.name = name;
            }
            tx.commit().await?;
        }
    }

    fn count(&mut self, names: &Option<Vec<String>>) -> u32 {
        let count = self.names.entry(self.hasher.hash_one(names)).or_default();
        *count += 1;
        *count
    }

    fn fail(&mut self, path: &[String], why: &str) {
        self.done.failed += 1;
        if self.done.problems.len() < PROBLEMS {
            self.done.problems.push(Problem { path: path.join("/"), why: why.into() });
        }
    }
}

impl Together {
    fn is_full(&self) -> bool {
        self.files.len() >= MOST || self.bytes >= TOGETHER
    }
}
