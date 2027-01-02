//! `raff import <folder> <email>`: takes all files of a normal folder, such as the one of
//! OpenCloud. It can run again and again: then only what is new comes.

use std::collections::{HashMap, HashSet};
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
use raff_db::{Db, drives, people, versions};
use time::OffsetDateTime;
use tokio::fs::{self, File};
use tokio::io::AsyncReadExt;
use tokio::time::sleep;
use uuid::Uuid;
use walkdir::{DirEntry, WalkDir};

use crate::device::LoggedIn;
use crate::files::need_folder;
use crate::migrate::Version;
use crate::saving::{
    Arrived, New, Old, disk_error, forget, must_fit, save, save_folders, save_old,
};

/// So many are compared at once with what is there already, and saved together.
const TOGETHER: usize = 1000;
/// Small files come into one file on the disk, up to so many bytes.
const FULL: u64 = 32 * 1024 * 1024;
/// A bigger one gets a file of its own.
const BIG: u64 = 8 * 1024 * 1024;
const PIECE: usize = 1024 * 1024;
const NO_FILE: &str = "It is a link, or no file at all.";
/// Older versions and other things that OpenCloud keeps next to the files of people.
pub(crate) const OF_OPENCLOUD: [&str; 3] = [".oc-nodes", ".oc-tmp", ".Trash"];

pub struct Import {
    pub(crate) db: Db,
    pub(crate) disk: Disk,
    /// Somebody who may change the folder that everything goes to.
    pub(crate) me: LoggedIn,
    pub(crate) from: PathBuf,
    pub(crate) to: Uuid,
    /// What the progress says in front.
    pub(crate) name: String,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Done {
    pub files: u64,
    /// So many were there already.
    pub before: usize,
    /// These were changed in Raff after that, and stay as they are.
    pub newer: Vec<PathBuf>,
    /// Older versions of files.
    pub versions: usize,
    /// What did not come, and why.
    pub missing: Vec<String>,
}

impl Done {
    pub(crate) fn missing(&mut self, what: &Path, why: &str) {
        self.missing.push(format!("{}: {why}", what.display()));
    }
}

/// A file, or an older version, that Raff does not have yet.
struct Found<To> {
    path: PathBuf,
    /// Where it goes: the names of its folders and its own, or the file that it is a version of.
    to: To,
    bytes: u64,
    changed_at: OffsetDateTime,
}

type Way = Vec<String>;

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
        let to = drives::home(&db, person).await.map_err(|e| e.to_string())?;
        let me = LoggedIn::on_the_server(person);
        Ok(Self { db, disk, me, from: from.into(), to, name: String::new() })
    }

    /// How many files are new, and how many bytes they have. Changes nothing. Without a folder to
    /// compare with, all of them are new.
    pub(crate) async fn count(
        db: &Db,
        from: &Path,
        to: Option<Uuid>,
        done: &mut Done,
    ) -> ApiResult<(u64, u64)> {
        let (mut files, mut bytes, mut walk) = (0, 0, walk(from));
        while let Some((_, some)) = next(db, from, &mut walk, to, done).await? {
            files += some.len() as u64;
            bytes += some.iter().map(|file| file.bytes).sum::<u64>();
        }
        Ok((files, bytes))
    }

    /// If something is wrong with one file, the others still come. This ends early only if there is
    /// no more room, or no database.
    pub async fn all(&self, done: &mut Done) -> ApiResult<()> {
        // Once through everything only to count, so that everybody sees how much is left.
        let (files, bytes) = {
            let done = &mut Done::default(); // it is said the second time
            Self::count(&self.db, &self.from, Some(self.to), done).await?
        };
        let (bar, before) = (self.bar(bytes)?, done.files);
        let say = |done: u64| {
            let (done, files) = (HumanCount(done - before), HumanCount(files));
            bar.set_message(format!("{done} of {files} files"));
        };
        say(before);

        let mut walk = walk(&self.from);
        while let Some((folders, some)) =
            next(&self.db, &self.from, &mut walk, Some(self.to), done).await?
        {
            let save = async || save_folders(&self.db, &self.me, self.to, &folders).await;
            for (at, why) in patient(save).await?.1 {
                let way = folders.get(at).map(|way| way.join("/"));
                done.missing(&self.from.join(way.unwrap_or_default()), &why);
            }
            for pack in packs(some) {
                self.take(pack, done, &bar).await?;
                say(done.files);
            }
        }
        bar.finish_and_clear();
        Ok(())
    }

    /// The same for older versions.
    pub(crate) async fn count_versions(
        db: &Db,
        all: &[Version],
        to: Option<Uuid>,
        done: &mut Done,
    ) -> ApiResult<usize> {
        let mut count = 0;
        for some in all.chunks(TOGETHER) {
            let (new, without) = new_versions(db, some, to, done).await?;
            count += new.len() + without.len();
        }
        Ok(count)
    }

    /// Older versions of files that are there already.
    pub(crate) async fn versions(&self, all: Vec<Version>, done: &mut Done) -> ApiResult<()> {
        let bytes = |version: &Version| version.file.metadata().map_or(0, |about| about.len());
        let bar = self.bar(all.iter().map(bytes).sum())?;
        bar.set_message("older versions");
        for some in all.chunks(TOGETHER) {
            let (new, without) = new_versions(&self.db, some, Some(self.to), done).await?;
            for file in without {
                done.missing(file, "Raff does not have this file.");
            }
            for pack in packs(new) {
                self.take_old(pack, done, &bar).await?;
            }
        }
        bar.finish_and_clear();
        Ok(())
    }

    fn bar(&self, bytes: u64) -> ApiResult<ProgressBar> {
        let look = "{prefix}{bar:24} {decimal_bytes} of {decimal_total_bytes} · {msg} · \
                    {decimal_bytes_per_sec} · {eta} left";
        let bar = ProgressBar::new(bytes).with_style(ProgressStyle::with_template(look)?);
        let name = if self.name.is_empty() { "" } else { &format!("{}  ", self.name) };
        Ok(bar.with_prefix(name.to_owned()))
    }

    /// Saves all of them together.
    async fn take(
        &self,
        files: Vec<Found<Way>>,
        done: &mut Done,
        bar: &ProgressBar,
    ) -> ApiResult<()> {
        let saved = self.write(files, done, bar, async |arrived, files| {
            let new: Vec<_> =
                files.iter().filter_map(|(file, content)| file.saved(content.clone())).collect();
            save(&self.db, &self.disk, &self.me, self.to, arrived, &new).await
        });
        let (files, saved) = saved.await?;
        for ((file, _), outcome) in files.iter().zip(saved) {
            match outcome.problem {
                None => done.files += 1,
                Some(why) => done.missing(&self.from.join(file.to.join("/")), &why),
            }
        }
        Ok(())
    }

    /// The same for older versions.
    async fn take_old(
        &self,
        files: Vec<Found<Uuid>>,
        done: &mut Done,
        bar: &ProgressBar,
    ) -> ApiResult<()> {
        let saved = self.write(files, done, bar, async |arrived, files| {
            let old = files.iter().map(|(file, content)| Old {
                file: file.to,
                changed_at: file.changed_at,
                content: content.clone(),
            });
            let old: Vec<_> = old.collect();
            save_old(&self.db, &self.disk, &self.me, self.to, arrived, &old).await
        });
        done.versions += saved.await?.1;
        Ok(())
    }

    /// Writes them into one new file on the disk, and lets `save` put that into the tables.
    async fn write<To, Saved>(
        &self,
        files: Vec<Found<To>>,
        done: &mut Done,
        bar: &ProgressBar,
        save: impl AsyncFn(Arrived<'_>, &[(Found<To>, Content)]) -> ApiResult<Saved>,
    ) -> ApiResult<(Vec<(Found<To>, Content)>, Saved)> {
        let bytes = files.iter().map(|file| file.bytes).sum();
        let drive = need_folder(&self.db, &self.me, self.to, Level::Edit).await?.drive;
        must_fit(&self.db, &self.disk, drive, bytes).await?;
        let ending = if is_big(&files) { "" } else { ".tar" };
        let on_disk = &saving::begin(&self.db, ending).await?;
        let saved = async {
            let (bytes, files) = self.copy(on_disk, files, done, bar).await?;
            let arrived = Arrived { on_disk, bytes, upload: None };
            let saved = patient(async || save(arrived, &files).await).await?;
            Ok((files, saved))
        };
        let saved = saved.await;
        if saved.is_err() {
            forget(&self.db, &self.disk, on_disk).await;
        }
        saved
    }

    /// Says how long the new file is, and what is in it.
    async fn copy<To>(
        &self,
        on_disk: &Arriving,
        files: Vec<Found<To>>,
        done: &mut Done,
        bar: &ProgressBar,
    ) -> ApiResult<(u64, Vec<(Found<To>, Content)>)> {
        let mut writer = self.disk.create(&on_disk.path).await.map_err(disk_error)?;
        let mut new = Vec::new();
        if !is_big(&files) {
            let mut pack = Pack::new(writer);
            for file in files {
                bar.inc(file.bytes);
                match fs::read(&file.path).await {
                    Ok(bytes) => {
                        pack.write(&bytes).await.map_err(disk_error)?;
                        new.push((file, pack.end_file().await.map_err(disk_error)?));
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
            new.push((file, Content { hash, bytes, position: 0 }));
        }
        writer.confirm().await.map_err(disk_error)?;
        Ok((writer.bytes(), new))
    }
}

impl Found<Way> {
    fn saved(&self, content: Content) -> Option<New> {
        let (name, folders) = self.to.split_last()?;
        Some(New {
            folders: folders.to_vec(),
            name: name.clone(),
            changed_at: Some(self.changed_at),
            if_exists: IfExists::NewVersion,
            content,
        })
    }
}

fn walk(from: &Path) -> Walk<impl Iterator<Item = walkdir::Result<DirEntry>> + use<>> {
    let is_opencloud = from.join(".oc-nodes").exists();
    let all = WalkDir::new(from).min_depth(1).sort_by_file_name().into_iter();
    let entries = all.filter_entry(move |entry| {
        let is_theirs = OF_OPENCLOUD.iter().any(|name| entry.file_name() == *name);
        !(is_opencloud && entry.depth() == 1 && is_theirs)
    });
    Walk { entries, seen: HashSet::new(), number: RandomState::new() }
}

/// The next folders, and the next files that are not there yet. Nothing at the end.
async fn next(
    db: &Db,
    from: &Path,
    walk: &mut Walk<impl Iterator<Item = walkdir::Result<DirEntry>>>,
    to: Option<Uuid>,
    done: &mut Done,
) -> ApiResult<Option<(Vec<Way>, Vec<Found<Way>>)>> {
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
        let names = path.strip_prefix(from).unwrap_or(&path).iter();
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
                files.push(Found { path, to: way, bytes: about.len(), changed_at });
            }
            Some(_) => done.missing(&path, NO_FILE),
        }
    }
    if is_end {
        return Ok(None);
    }
    let Some(to) = to else { return Ok(Some((folders, files))) };
    let paths: Vec<_> = files.iter().map(|file| file.to.join("/")).collect();
    let bytes: Vec<_> = files.iter().map(|file| file.bytes.cast_signed()).collect();
    let dates: Vec<_> = files.iter().map(|file| Some(file.changed_at)).collect();
    let mut there = saving::there(db, to, &paths, &bytes, &dates).await?;
    // Whoever goes on working in Raff does not get an old version back.
    there.retain(|there| there.is_same || there.is_newer);
    let there: HashMap<_, _> = there.iter().map(|there| (there.at, there.is_newer)).collect();
    let mut new = Vec::new();
    for (file, at) in files.into_iter().zip(1..) {
        match there.get(&at) {
            None => new.push(file),
            Some(true) => done.newer.push(file.path),
            Some(false) => done.before += 1,
        }
    }
    Ok(Some((folders, new)))
}

/// The older versions that are not there yet, and those of files that are not there.
async fn new_versions<'a>(
    db: &Db,
    some: &'a [Version],
    to: Option<Uuid>,
    done: &mut Done,
) -> ApiResult<(Vec<Found<Uuid>>, Vec<&'a Path>)> {
    let paths: Vec<_> = some.iter().map(|version| name::normal(&version.path)).collect();
    let there = match to {
        Some(to) => saving::there(db, to, &paths, &[], &[]).await?,
        None => vec![],
    };
    let files: HashMap<_, _> =
        there.iter().filter(|it| it.is_file).map(|it| (it.at, it.id)).collect();
    let (mut found, mut without) = (Vec::new(), Vec::new());
    for (Version { file, changed_at, .. }, at) in some.iter().zip(1..) {
        match (file.symlink_metadata(), files.get(&at)) {
            (Err(error), _) => done.missing(file, &error.to_string()),
            (Ok(about), _) if !about.is_file() => done.missing(file, NO_FILE),
            (_, None) => without.push(file.as_path()),
            (Ok(about), Some(&to)) => found.push(Found {
                path: file.clone(),
                to,
                bytes: about.len(),
                changed_at: *changed_at,
            }),
        }
    }
    let to: Vec<_> = found.iter().map(|it| it.to).collect();
    let bytes: Vec<_> = found.iter().map(|it| it.bytes.cast_signed()).collect();
    let dates: Vec<_> = found.iter().map(|it| it.changed_at).collect();
    let known: HashSet<_> = versions::known(db, &to, &bytes, &dates).await?.into_iter().collect();
    let new = found.into_iter().zip(1..).filter(|(_, at)| !known.contains(at));
    Ok((new.map(|(version, _)| version).collect(), without))
}

fn is_big<To>(files: &[Found<To>]) -> bool {
    files.iter().any(|file| file.bytes > BIG)
}

/// What comes together into one file on the disk: many small ones, or a big one.
fn packs<To>(files: Vec<Found<To>>) -> Vec<Vec<Found<To>>> {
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
