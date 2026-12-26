//! `raff export <folder>`: writes everything as normal files and folders, for whoever wants to use
//! something else than Raff one day. What is in the trash and older versions are not in it.

use std::fmt::Display;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use raff_core::disk::{Content, Disk};
use raff_core::name;
use raff_db::files::{self, After, Item, Stored};
use raff_db::scanning::Scan;
use raff_db::{Db, Error, drives};
use uuid::Uuid;

/// So many lines of a folder at once.
const SOME: i64 = 1000;

pub struct Export {
    pub db: Db,
    pub disk: Disk,
}

/// How many files were written, and how many things are missing because something went wrong.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Done {
    pub files: usize,
    pub missing: usize,
}

impl Done {
    fn missing(&mut self, what: &Path, why: impl Display) {
        self.missing += 1;
        tracing::error!("missing: {}: {why}", what.display());
    }
}

impl Export {
    /// If something goes wrong with one file, the others still come.
    pub async fn all(&self, to: &Path) -> Result<Done, String> {
        let cannot = |e: io::Error| format!("cannot write into {to:?}: {e}");
        fs::create_dir_all(to).map_err(cannot)?;
        if fs::read_dir(to).map_err(cannot)?.next().is_some() {
            return Err(format!("{to:?} has something in it already. Choose an empty folder"));
        }
        let mut done = Done::default();
        let mut last = Uuid::nil();
        while let Some(drive) =
            drives::next_after(&self.db, last).await.map_err(|e| e.to_string())?
        {
            last = drive.id;
            let folder = to.join(if drive.is_shared { "Shared" } else { "People" });
            fs::create_dir_all(&folder).map_err(cannot)?;
            let name = name::checked(&drive.name.replace('/', "-"));
            let folder = free(&folder, &name.unwrap_or_else(|| drive.id.to_string()));
            fs::create_dir(&folder).map_err(cannot)?;
            self.drive(drive.folder, folder, &mut done).await.map_err(|e| e.to_string())?;
        }
        Ok(done)
    }

    async fn drive(&self, top: Uuid, folder: PathBuf, done: &mut Done) -> Result<(), Error> {
        let mut folders = vec![(top, folder)];
        while let Some((id, folder)) = folders.pop() {
            let mut after = After::default();
            loop {
                let items = files::list(&self.db, Uuid::nil(), id, &after, SOME).await?;
                let Some(last) = items.last() else { break };
                after = last.into();
                for item in items {
                    let path = free(&folder, &item.name);
                    if !item.is_folder {
                        self.file(&item, path, done).await?;
                    } else if let Err(error) = fs::create_dir(&path) {
                        done.missing(&path, error);
                    } else {
                        folders.push((item.id, path));
                    }
                }
            }
        }
        Ok(())
    }

    async fn file(&self, item: &Item, path: PathBuf, done: &mut Done) -> Result<(), Error> {
        let Some(stored) = files::content(&self.db, Uuid::nil(), item.id, None, 0).await? else {
            return Ok(()); // deleted right now
        };
        if stored.scan == Some(Scan::Infected) {
            done.missing(&path, "it has a virus");
            return Ok(());
        }
        let Stored { path: on_disk, position, bytes, hash, .. } = stored;
        let content = Content {
            hash: hash.try_into().unwrap_or_default(),
            bytes: bytes.cast_unsigned(),
            position: position.cast_unsigned(),
        };
        let changed_at = item.changed_at.into();
        match self.disk.copy_out(&on_disk, content, path.clone(), changed_at).await {
            Ok(true) => done.files += 1,
            Ok(false) => done.missing(&path, "it is damaged. This is what is left of it"),
            Err(error) => done.missing(&path, error),
        }
        Ok(())
    }
}

/// Names that are different here can be the same on another disk, or after a "/" is taken out.
fn free(folder: &Path, name: &str) -> PathBuf {
    let others = (2..).map(|number| name::numbered(name, number));
    let mut names = std::iter::once(name.to_owned()).chain(others).map(|name| folder.join(name));
    names.find(|path| !path.exists()).unwrap_or_else(|| folder.join(name))
}
