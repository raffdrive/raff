//! Work for quiet moments: deletes what nobody can get back any more, and keeps the disk tidy.
//! It can stop at any moment, and goes on the next time.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use raff_core::disk::{Content, Disk, Pack};
use raff_db::cleaning::{self, OnDisk};
use raff_db::{Db, drives, saving};
use tokio::sync::Notify;
use tokio::time::{Instant, timeout};
use tokio_util::sync::CancellationToken;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Every hour, or as soon as somebody wants their space back.
#[derive(Clone, Default)]
pub struct Wake(Arc<Notify>);

impl Wake {
    pub fn now(&self) {
        self.0.notify_one();
    }
}

#[derive(Clone)]
pub struct Cleaner {
    pub db: Db,
    pub disk: Disk,
    pub days: i32,
}

impl Cleaner {
    pub async fn run(self, wake: Wake, stop: CancellationToken) {
        while !stop.is_cancelled() {
            let work = {
                let (cleaner, stop) = (self.clone(), stop.clone());
                // On its own, so that a mistake in here never stops the server.
                tokio::spawn(async move { stop.run_until_cancelled(cleaner.all()).await })
            };
            if let Err(error) = work.await {
                tracing::error!(%error, "cleaning up failed, trying again in an hour");
            }
            let hour = timeout(Duration::from_hours(1), wake.0.notified());
            let _ = stop.run_until_cancelled(hour).await;
        }
    }

    /// If one part fails, the others still happen. Says whether all of them worked.
    pub async fn all(&self) -> bool {
        let report = |name: &str, done: Result<()>| match done {
            Ok(()) => true,
            Err(error) => {
                tracing::error!(%error, "{name} failed, trying again in an hour");
                false
            }
        };
        report("emptying the trash", self.empty_trash().await)
            & report("deleting old versions", self.old_versions().await)
            & report("forgetting old uploads", self.old_uploads().await)
            & report("deleting from the disk", self.remove_from_disk().await)
            & report("filling holes on the disk", self.fill_holes().await)
            & report("putting small files together", self.join_small().await)
            & report("reading the disk again", self.check_some().await)
    }

    async fn empty_trash(&self) -> Result<()> {
        for drive in cleaning::drives(&self.db, self.days).await? {
            loop {
                let mut tx = self.db.begin().await?;
                drives::lock(&mut *tx, drive).await?;
                let is_more = cleaning::empty_trash(&mut tx, drive, self.days).await?;
                tx.commit().await?;
                if !is_more {
                    break;
                }
            }
        }
        Ok(())
    }

    async fn old_versions(&self) -> Result<()> {
        loop {
            let mut tx = self.db.begin().await?;
            let is_more = cleaning::old_versions(&mut tx, self.days).await?;
            tx.commit().await?;
            if !is_more {
                return Ok(());
            }
        }
    }

    async fn old_uploads(&self) -> Result<()> {
        Ok(cleaning::old_uploads(&self.db).await?)
    }

    async fn remove_from_disk(&self) -> Result<()> {
        let (mut stay, mut problem) = (Vec::new(), None);
        while stay.len() < 100 {
            let mut tx = self.db.begin().await?;
            let next = cleaning::next_to_remove(&mut *tx, &stay).await?;
            let Some((id, path)) = next else { break };
            // If the power fails before the commit, the line is still there, and this happens again.
            match self.disk.remove(&path).await {
                Ok(()) => tx.commit().await?,
                Err(error) => {
                    tx.rollback().await?;
                    stay.push(id);
                    problem = Some(format!("{path}: {error}"));
                }
            }
        }
        problem.map_or(Ok(()), |problem| Err(problem.into()))
    }

    async fn fill_holes(&self) -> Result<()> {
        loop {
            let left = cleaning::next_with_holes(&self.db).await?;
            if left.is_empty() || !self.has_room(&left)? {
                return Ok(());
            }
            self.move_to_new(left).await?;
        }
    }

    async fn join_small(&self) -> Result<()> {
        loop {
            let small = cleaning::next_small(&self.db).await?;
            if small.is_empty() || !self.has_room(&small)? {
                return Ok(());
            }
            self.move_to_new(small).await?;
        }
    }

    /// Both the old and the new one need room for a week.
    fn has_room(&self, contents: &[OnDisk]) -> Result<bool> {
        let bytes: i64 = contents.iter().map(|content| content.bytes).sum();
        Ok(self.disk.has_room(bytes.cast_unsigned())?)
    }

    /// Writes these bytes into one new file. The old ones leave the disk a week later. What is
    /// damaged stays in its old file.
    async fn move_to_new(&self, contents: Vec<OnDisk>) -> Result<()> {
        let arriving = saving::begin(&self.db, ".tar").await?;
        let mut pack = Pack::new(self.disk.create(&arriving.path).await?);
        let (mut moved, mut damaged) = (Vec::new(), Vec::new());
        let mut new_places = HashMap::new(); // two drives can have the same bytes at the same place
        for old in &contents {
            if let Some(&position) = new_places.get(&(old.stored, old.position)) {
                moved.push((old.id, position));
                continue;
            }
            let (position, bytes) = (old.position.cast_unsigned(), old.bytes.cast_unsigned());
            match pack.copy(&self.disk, &old.path, position, bytes).await? {
                Some(Content { hash, position, .. }) if hash[..] == old.hash => {
                    let position = position.cast_signed();
                    new_places.insert((old.stored, old.position), position);
                    moved.push((old.id, position));
                }
                _ => {
                    tracing::error!(path = old.path, position, "this file on the disk is damaged");
                    damaged.push(old);
                }
            }
        }
        let bytes = pack.confirm().await?;
        let mut old: Vec<_> = contents.iter().map(|old| old.stored).collect();
        old.dedup();
        let mut tx = self.db.begin().await?;
        if cleaning::moved(&mut tx, &old, &arriving, bytes.cast_signed(), &moved).await? {
            tx.commit().await?;
        } else {
            tx.rollback().await?;
            crate::saving::forget(&self.db, &self.disk, &arriving).await;
        }
        Ok(cleaning::damaged(&self.db, &damaged).await?)
    }

    /// Disks forget, slowly and in silence. So every byte is read again once a month, a few minutes
    /// every hour, as long as there is still a backup that has it.
    async fn check_some(&self) -> Result<()> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_mins(3) {
            let contents = cleaning::next_to_check(&self.db).await?;
            let Some(stored) = contents.first().map(|content| content.stored) else { break };
            self.check(stored, &contents).await?;
        }
        Ok(())
    }

    /// `raff check`: reads everything again, right now. Says how many files on the disk are not
    /// what they were.
    pub async fn check_all(&self) -> Result<usize> {
        let (mut last, mut damaged) = (0, 0);
        loop {
            let contents = cleaning::next_after(&self.db, last).await?;
            let Some(content) = contents.first() else { return Ok(damaged) };
            last = content.stored;
            damaged += usize::from(!self.check(last, &contents).await?);
        }
    }

    /// Files on the disk that the database does not know. In the database there is always a line
    /// before a file, so this only happens after a restore: they came after the backup.
    pub async fn unknown(&self) -> Result<Vec<String>> {
        let mut unknown = Vec::new();
        for day in self.disk.days().await? {
            let files = self.disk.of_day(&day).await?;
            unknown.extend(cleaning::unknown(&self.db, &files).await?);
        }
        unknown.retain(|path| self.disk.has(path)); // it may have left the disk right now
        Ok(unknown)
    }

    /// Is everything in this file on the disk still what was saved?
    async fn check(&self, stored: i64, contents: &[OnDisk]) -> Result<bool> {
        let mut damaged = Vec::new();
        for content in contents {
            if !is_intact(&self.db, &self.disk, content).await? {
                damaged.push(content.id);
            }
        }
        cleaning::checked(&self.db, stored, &damaged).await?;
        Ok(damaged.is_empty())
    }
}

/// Reads it again. If it is not what was saved, the log says which files that are.
pub async fn is_intact(db: &Db, disk: &Disk, on_disk: &OnDisk) -> Result<bool> {
    let content = Content {
        hash: on_disk.hash.as_slice().try_into()?,
        bytes: on_disk.bytes.cast_unsigned(),
        position: on_disk.position.cast_unsigned(),
    };
    let error = match disk.is_intact(&on_disk.path, &content).await {
        Ok(true) => return Ok(true),
        Ok(false) => "it changed".to_owned(),
        Err(error) => error.to_string(),
    };
    let names = cleaning::names(db, on_disk.id).await?.join(", ");
    let help = "Copy the file on the disk back from a backup, or upload it again";
    tracing::error!(on_disk = on_disk.path, error, "damaged: {names}. {help}");
    Ok(false)
}
