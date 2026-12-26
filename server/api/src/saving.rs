//! Puts files whose bytes are on the disk into the tables: all files of one upload together, in one
//! step. After that they are saved, and only then anybody is told so.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use axkit::prelude::*;
use raff_core::disk::{Content, Disk};
use raff_core::name::numbered;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, DEEPEST, Node};
use raff_db::saving::{self, Arriving, Contents, Existing, Files};
use raff_db::{Db, Error, PgConnection};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{hold_folder, too_deep};

/// What happens if a file with this name is there already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum IfExists {
    /// This one becomes its newest version. If it is the same as the newest one, nothing changes.
    #[default]
    NewVersion,
    /// This one gets a number after its name.
    KeepBoth,
    /// This one is not saved.
    Skip,
}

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
    /// It is saved, and this is its ID.
    pub id: Option<Uuid>,
    /// The name it has now.
    pub name: String,
    /// Why it is not saved.
    pub problem: Option<String>,
}

impl Outcome {
    pub fn problem(name: String, problem: &str) -> Self {
        Self { id: None, name, problem: Some(problem.into()) }
    }
}

/// Saves all of them. If this fails, the file on the disk is not needed any more and goes away too.
pub async fn save(
    db: &Db,
    disk: &Disk,
    me: &LoggedIn,
    folder: Uuid,
    (arriving, bytes): (&Arriving, u64),
    files: &[New],
) -> ApiResult<Vec<Outcome>> {
    for _ in 0..10 {
        let mut tx = db.begin().await?;
        let folder = hold_folder(&mut tx, me, folder).await?;
        let step = Step { tx: &mut tx, me, folder, arriving, bytes: bytes.cast_signed() };
        match step.save(files).await {
            Ok(Some((outcomes, is_needed))) => {
                tx.commit().await?;
                if !is_needed {
                    forget(db, disk, arriving).await;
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
    arriving: &'a Arriving,
    bytes: i64,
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
            let Some(&folder) = folders.get(file.folders.as_slice()) else {
                let no_folder = || "There is a file where its folder should be.".into();
                outcome.problem.get_or_insert_with(no_folder);
                continue;
            };
            let there = existing.get(&(folder, file.name.as_str()));
            let is_twice = names.contains(&(folder, file.name.clone()));
            let (into, id) = match (there, file.if_exists) {
                (Some(_), IfExists::KeepBoth) => {
                    outcome.name = self.free_name(folder, &file.name, &names).await?;
                    (&mut new, Uuid::now_v7())
                }
                (_, IfExists::KeepBoth) if is_twice => {
                    outcome.name = self.free_name(folder, &file.name, &names).await?;
                    (&mut new, Uuid::now_v7())
                }
                _ if is_twice => {
                    outcome.problem = Some("There is another file with this name.".into());
                    continue;
                }
                (Some(there), _) if there.is_folder => {
                    outcome.problem = Some("There is a folder with this name.".into());
                    continue;
                }
                (Some(there), how) => {
                    outcome.id = Some(there.id);
                    let is_same = there.hash.as_deref() == Some(&file.content.hash);
                    if how == IfExists::Skip || is_same {
                        continue;
                    }
                    (&mut newer, there.id)
                }
                (None, _) => (&mut new, Uuid::now_v7()),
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
        for files in [&new, &newer] {
            saving::add_versions(&mut *self.tx, person, files).await?;
            changes::add(&mut *self.tx, drive, &files.ids, Kind::Saved).await?;
            let (who, what) = (self.me.who(), What::FileSaved);
            actions::add_files(&mut *self.tx, who, what, drive, &files.ids, &files.names).await?;
        }
        if is_needed {
            saving::finish(&mut *self.tx, self.arriving.id, self.bytes).await?;
        }
        Ok(Some((outcomes, is_needed)))
    }

    /// The ID of every folder that these files are in. The missing ones are made.
    async fn folders<'f>(
        &mut self,
        files: &'f [New],
        outcomes: &mut [Outcome],
    ) -> Result<HashMap<&'f [String], Uuid>, Error> {
        let mut found = HashMap::from([(&[][..], self.folder.id)]);
        if files.iter().all(|file| file.folders.is_empty()) {
            return Ok(found);
        }
        let room = DEEPEST - files::depth(&mut *self.tx, self.folder.id).await?;
        let mut ways = BTreeSet::new();
        for (file, outcome) in files.iter().zip(outcomes) {
            if file.folders.len() as i64 > room {
                outcome.problem = Some(too_deep());
            } else {
                ways.insert(file.folders.as_slice());
            }
        }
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
            let mut there = saving::folders(&mut *self.tx, &above, &names).await?;
            if there.len() < ways.len() {
                let (person, drive) = (self.me.session.person, self.folder.drive);
                let new = saving::add_folders(&mut *self.tx, drive, person, &above, &names).await?;
                changes::add(&mut *self.tx, drive, &new, Kind::Saved).await?;
                there = saving::folders(&mut *self.tx, &above, &names).await?;
            }
            for folder in there.into_iter().filter(|there| there.is_folder) {
                let at = usize::try_from(folder.at - 1).unwrap_or(usize::MAX);
                if let Some(way) = ways.get(at) {
                    found.insert(way, folder.id);
                }
            }
        }
        Ok(found)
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

    /// Saves the bytes, and fills in for each file which ones it has. Says whether any are new.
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
        let saved = saving::add_contents(&mut *self.tx, drive, self.arriving.id, &columns).await?;
        let new: Vec<_> = saved.iter().filter(|content| content.is_new).collect();
        if !new.is_empty() {
            let bytes = new.iter().map(|content| content.bytes).sum();
            saving::use_space(&mut *self.tx, drive, bytes).await?;
        }
        let ids: HashMap<_, _> =
            saved.iter().map(|content| (content.hash.as_slice(), content.id)).collect();
        for files in files {
            files.contents =
                files.hashes.iter().filter_map(|hash| ids.get(hash.as_slice()).copied()).collect();
        }
        Ok(!new.is_empty())
    }

    /// "Boat (2).jpg", or the first number that is free.
    async fn free_name(
        &mut self,
        folder: Uuid,
        name: &str,
        names: &HashSet<(Uuid, String)>,
    ) -> Result<String, Error> {
        let mut first = 2;
        loop {
            let some: Vec<_> = (first..first + 50).map(|number| numbered(name, number)).collect();
            let taken = saving::taken(&mut *self.tx, folder, &some).await?;
            let is_free =
                |name: &String| !taken.contains(name) && !names.contains(&(folder, name.clone()));
            if let Some(free) = some.into_iter().find(is_free) {
                return Ok(free);
            }
            first += 50;
        }
    }
}
