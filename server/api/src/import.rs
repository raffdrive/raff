//! `raff import <folder> <email>`: takes all files of a normal folder, such as the one of
//! OpenCloud. It can run again and again: then only what is new comes.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axkit::prelude::{ApiResult, StatusCode};
use indicatif::{HumanCount, ProgressBar, ProgressStyle};
use raff_core::disk::{Content, Disk, Fingerprint, Pack};
use raff_core::name;
use raff_db::access::Level;
use raff_db::saving::{self, Arriving, IfExists};
use raff_db::{Db, drives, people};
use time::OffsetDateTime;
use tokio::fs::{self, File};
use tokio::io::AsyncReadExt;
use tokio::time::sleep;
use uuid::Uuid;
use walkdir::{DirEntry, WalkDir};

use crate::device::LoggedIn;
use crate::files::need_folder;
use crate::saving::{Arrived, New, disk_error, forget, must_fit, save, save_folders};

/// So many are compared at once with what is there already, and saved together.
const TOGETHER: usize = 1000;
/// Small files come into one file on the disk, up to so many bytes.
const FULL: u64 = 32 * 1024 * 1024;
/// A bigger one gets a file of its own.
const BIG: u64 = 8 * 1024 * 1024;
const PIECE: usize = 1024 * 1024;
/// Older versions and other things that OpenCloud keeps next to the files of people.
const OF_OPENCLOUD: [&str; 3] = [".oc-nodes", ".oc-tmp", ".Trash"];

pub struct Import {
    db: Db,
    disk: Disk,
    me: LoggedIn,
    from: PathBuf,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Done {
    pub files: u64,
    /// So many were there already.
    pub before: usize,
    /// So many were changed in Raff after that, and stay as they are.
    pub newer: usize,
    /// What did not come, and why.
    pub missing: Vec<String>,
}

impl Done {
    fn missing(&mut self, what: &Path, why: &str) {
        self.missing.push(format!("{}: {why}", what.display()));
    }
}

/// A file that Raff does not have yet.
struct Found {
    path: PathBuf,
    /// Its folders, and its own name.
    way: Vec<String>,
    bytes: u64,
    changed_at: OffsetDateTime,
}

/// On the way through everything, always in the same order.
struct Walk<Entries> {
    entries: Entries,
    /// All files so far, as a number each. A million of them would need too much memory.
    seen: HashSet<u64>,
    number: RandomState,
}

impl Import {
    pub async fn new(db: Db, disk: Disk, from: &Path, email: &str) -> Result<Self, String> {
        if !from.is_dir() {
            return Err(format!("{from:?} is not a folder"));
        }
        let person = people::login(&db, email).await.map_err(|e| e.to_string())?;
        let person = person.ok_or("nobody can log in with this email")?.person;
        Ok(Self { db, disk, me: LoggedIn::on_the_server(person), from: from.into() })
    }

    /// If something is wrong with one file, the others still come. This ends early only if there is
    /// no more room, or no database.
    pub async fn all(&self, done: &mut Done) -> ApiResult<()> {
        let to = drives::home(&self.db, self.me.session.person).await?;
        // Once through everything only to count, so that everybody sees how much is left.
        let (mut files, mut bytes) = (0, 0);
        let mut walk = self.walk();
        while let Some((_, some)) = self.next(&mut walk, to, &mut Done::default()).await? {
            files += some.len() as u64;
            bytes += some.iter().map(|file| file.bytes).sum::<u64>();
        }
        let look = "{bar:24} {decimal_bytes} of {decimal_total_bytes} · {msg} · \
                    {decimal_bytes_per_sec} · {eta} left";
        let bar = ProgressBar::new(bytes).with_style(ProgressStyle::with_template(look)?);
        let say =
            |done| bar.set_message(format!("{} of {} files", HumanCount(done), HumanCount(files)));
        say(0);

        let mut walk = self.walk();
        while let Some((folders, some)) = self.next(&mut walk, to, done).await? {
            let save = async || save_folders(&self.db, &self.me, to, &folders).await;
            for (at, why) in patient(save).await?.1 {
                let way = folders.get(at).map(|way| way.join("/"));
                done.missing(&self.from.join(way.unwrap_or_default()), &why);
            }
            for pack in packs(some) {
                self.take(pack, to, done, &bar).await?;
                say(done.files);
            }
        }
        bar.finish_and_clear();
        Ok(())
    }

    fn walk(&self) -> Walk<impl Iterator<Item = walkdir::Result<DirEntry>> + use<>> {
        let is_opencloud = self.from.join(".oc-nodes").exists();
        let all = WalkDir::new(&self.from).min_depth(1).sort_by_file_name().into_iter();
        let entries = all.filter_entry(move |entry| {
            let is_theirs = OF_OPENCLOUD.iter().any(|name| entry.file_name() == *name);
            !(is_opencloud && entry.depth() == 1 && is_theirs)
        });
        Walk { entries, seen: HashSet::new(), number: RandomState::new() }
    }

    /// The next folders, and the next files that are not there yet. Nothing at the end.
    async fn next(
        &self,
        walk: &mut Walk<impl Iterator<Item = walkdir::Result<DirEntry>>>,
        to: Uuid,
        done: &mut Done,
    ) -> ApiResult<Option<(Vec<Vec<String>>, Vec<Found>)>> {
        let (mut folders, mut files, mut is_end) = (Vec::new(), Vec::new(), true);
        for entry in walk.entries.by_ref().take(TOGETHER) {
            is_end = false;
            let about = entry.and_then(|entry| Ok((entry.metadata()?, entry.into_path())));
            let (about, path) = match about {
                Ok(about) => about,
                Err(error) => {
                    done.missing.push(error.to_string()); // it says which one
                    continue;
                }
            };
            let names = path.strip_prefix(&self.from).unwrap_or(&path).iter();
            let way = names.map(|name| name::checked(name.to_str()?)).collect::<Option<Vec<_>>>();
            match way {
                None => done.missing(&path, "Raff cannot have such a name."),
                Some(way) if about.is_dir() => folders.push(way),
                // Linux says that an "é" is not the same as an "é" which is written in another way.
                Some(way) if about.is_file() && !walk.seen.insert(walk.number.hash_one(&way)) => {
                    done.missing(&path, "There is another file with the same name.");
                }
                Some(way) if about.is_file() => {
                    // Some disks say that a file is from the year 50,000.
                    let changed_at = about.modified().ok().and_then(date);
                    let changed_at = changed_at.unwrap_or(OffsetDateTime::UNIX_EPOCH);
                    files.push(Found { path, way, bytes: about.len(), changed_at });
                }
                Some(_) => done.missing(&path, "It is a link, or no file at all."),
            }
        }
        if is_end {
            return Ok(None);
        }
        let paths: Vec<_> = files.iter().map(|file| file.way.join("/")).collect();
        let bytes: Vec<_> = files.iter().map(|file| file.bytes.cast_signed()).collect();
        let dates: Vec<_> = files.iter().map(|file| Some(file.changed_at)).collect();
        let mut there = saving::there(&self.db, to, &paths, &bytes, &dates).await?;
        // Whoever goes on working in Raff does not get an old version back.
        there.retain(|there| there.is_same || there.is_newer);
        let newer = there.iter().filter(|there| there.is_newer).count();
        done.newer += newer;
        done.before += there.len() - newer;
        let there: HashSet<_> = there.iter().map(|there| there.at).collect();
        let new = files.into_iter().zip(1..).filter(|(_, at)| !there.contains(at));
        Ok(Some((folders, new.map(|(file, _)| file).collect())))
    }

    /// Saves all of them together.
    async fn take(
        &self,
        files: Vec<Found>,
        to: Uuid,
        done: &mut Done,
        bar: &ProgressBar,
    ) -> ApiResult<()> {
        let bytes = files.iter().map(|file| file.bytes).sum();
        let drive = need_folder(&self.db, &self.me, to, Level::Edit).await?.drive;
        must_fit(&self.db, &self.disk, drive, bytes).await?;
        let ending = if is_big(&files) { "" } else { ".tar" };
        let on_disk = &saving::begin(&self.db, ending).await?;
        let saved = async {
            let (bytes, new) = self.copy(on_disk, files, done, bar).await?;
            let arrived = Arrived { on_disk, bytes, upload: None };
            let save = async || save(&self.db, &self.disk, &self.me, to, arrived, &new).await;
            patient(save).await.map(|saved| (new, saved))
        };
        let saved = saved.await;
        if saved.is_err() {
            forget(&self.db, &self.disk, on_disk).await;
        }
        let (new, saved) = saved?;
        for (file, outcome) in new.iter().zip(saved) {
            match outcome.problem {
                None => done.files += 1,
                Some(why) => {
                    let folder = self.from.join(file.folders.join("/"));
                    done.missing(&folder.join(&file.name), &why);
                }
            }
        }
        Ok(())
    }

    /// Writes them into one new file on the disk. Says how long that is, and what is in it.
    async fn copy(
        &self,
        on_disk: &Arriving,
        files: Vec<Found>,
        done: &mut Done,
        bar: &ProgressBar,
    ) -> ApiResult<(u64, Vec<New>)> {
        let mut writer = self.disk.create(&on_disk.path).await.map_err(disk_error)?;
        let mut new = Vec::new();
        if !is_big(&files) {
            let mut pack = Pack::new(writer);
            for file in files {
                bar.inc(file.bytes);
                match fs::read(&file.path).await {
                    Ok(bytes) => {
                        pack.write(&bytes).await.map_err(disk_error)?;
                        new.extend(file.saved(pack.end_file().await.map_err(disk_error)?));
                    }
                    Err(error) => done.missing(&file.path, &error.to_string()),
                }
            }
            return Ok((pack.confirm().await.map_err(disk_error)?, new));
        }
        for file in files {
            let mut fingerprint = Fingerprint::default();
            let mut piece = Vec::with_capacity(PIECE);
            let mut from = File::open(&file.path).await;
            loop {
                let read = match &mut from {
                    Ok(from) => from.read_buf(&mut piece).await,
                    Err(error) => Err(error.kind().into()),
                };
                match read {
                    Ok(0) => break,
                    Ok(bytes) => bar.inc(bytes as u64),
                    Err(error) => {
                        done.missing(&file.path, &error.to_string());
                        return Ok((0, new));
                    }
                }
                fingerprint.add(&piece);
                writer.write(&piece).await.map_err(disk_error)?;
                piece.clear();
            }
            let (hash, bytes) = (fingerprint.finish(), writer.bytes());
            new.extend(file.saved(Content { hash, bytes, position: 0 }));
        }
        writer.confirm().await.map_err(disk_error)?;
        Ok((writer.bytes(), new))
    }
}

impl Found {
    fn saved(self, content: Content) -> Option<New> {
        let Self { way: mut folders, changed_at, .. } = self;
        let name = folders.pop()?;
        let changed_at = Some(changed_at);
        Some(New { folders, name, changed_at, if_exists: IfExists::NewVersion, content })
    }
}

fn is_big(files: &[Found]) -> bool {
    files.iter().any(|file| file.bytes > BIG)
}

/// What comes together into one file on the disk: many small ones, or a big one.
fn packs(files: Vec<Found>) -> Vec<Vec<Found>> {
    let (big, small): (Vec<_>, _) = files.into_iter().partition(|file| file.bytes > BIG);
    let mut packs: Vec<_> = big.into_iter().map(|file| vec![file]).collect();
    let (mut pack, mut bytes) = (Vec::new(), 0);
    for file in small {
        if bytes + file.bytes > FULL {
            packs.push(mem::take(&mut pack));
            bytes = 0;
        }
        bytes += file.bytes;
        pack.push(file);
    }
    if !pack.is_empty() {
        packs.push(pack);
    }
    packs
}

/// Somebody else is busy with the same folders, or the database starts again. That passes.
async fn patient<T>(mut work: impl AsyncFnMut() -> ApiResult<T>) -> ApiResult<T> {
    const PASSES: [StatusCode; 2] =
        [StatusCode::SERVICE_UNAVAILABLE, StatusCode::INTERNAL_SERVER_ERROR];
    for seconds in [1, 2, 4, 8] {
        match work().await {
            Err(error) if PASSES.contains(&error.status) => {
                sleep(Duration::from_secs(seconds)).await;
            }
            done => return done,
        }
    }
    work().await
}

fn date(changed_at: SystemTime) -> Option<OffsetDateTime> {
    let (is_before, since) = match changed_at.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since) => (false, since),
        Err(error) => (true, error.duration()),
    };
    let since = time::Duration::try_from(since).ok()?;
    OffsetDateTime::UNIX_EPOCH.checked_add(if is_before { -since } else { since })
}

#[cfg(test)]
mod tests {
    use axkit::prelude::ApiError;

    use super::*;

    #[tokio::test]
    async fn it_waits_for_others_but_not_for_a_full_disk() {
        for (status, tries) in
            [(StatusCode::SERVICE_UNAVAILABLE, 2), (StatusCode::INSUFFICIENT_STORAGE, 1)]
        {
            let mut tried = 0;
            let done = patient(async || {
                tried += 1;
                if tried == 1 { Err(ApiError::new(status, "")) } else { Ok(()) }
            });
            assert_eq!((done.await.is_ok(), tried), (tries == 2, tries));
        }
    }
}
