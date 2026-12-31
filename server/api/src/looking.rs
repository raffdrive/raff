//! Looks inside every new file, in the background: its words for the search, and small pictures.
//! Nobody ever waits for it. A helper does the work, and the server only passes on what it said.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use raff_core::cache::{Cache, Size};
use raff_core::disk::Disk;
use raff_core::helper::{Helper, Inside, Models};
use raff_core::meanings::Meanings;
use raff_core::search::{self, Search};
use raff_db::cleaning::{self, OnDisk};
use raff_db::looking::{self, Seen};
use raff_db::{Db, reading, settings};
use tokio::sync::{Mutex, RwLock};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout};
use uuid::Uuid;

use crate::cleaning::{Result, is_intact};
use crate::tasks::Progress;

/// So many helpers at once, and so many megabytes for each.
const TOGETHER: usize = 2;
const MEMORY: u32 = 130;
/// For a file that needs more. Then it is the only one.
pub const MORE_MEMORY: u32 = 400;
/// For drawing the first page of a letter or a table, which is also alone then.
const COVER: u32 = 600;
/// What is seen waits this long for more, because writing it down takes a moment too.
const MOMENT: Duration = Duration::from_millis(500);
/// After this time, what is gone is forgotten first, also if very many files are waiting.
const A_WHILE: Duration = Duration::from_mins(10);

#[derive(Clone)]
pub struct Looking {
    pub cache: Cache,
    pub progress: Progress,
    /// How far it knows what the files are about.
    pub learning: Progress,
    /// How much it has read of what is written in pictures.
    pub reading: Progress,
    helper: Option<Arc<Both>>,
}

struct Both {
    helper: Helper,
    search: Search,
    meanings: Option<Meanings>,
    letters: Option<PathBuf>,
    /// Whoever has it may add words to the search, and nobody else ends it in the middle.
    keeper: Mutex<()>,
    is_alone: RwLock<()>,
}

impl Looking {
    /// Without a helper, there are no pictures, and only names can be found.
    pub fn new(cache: Cache, helper: Option<Helper>, models: Models) -> Self {
        let helper = helper.map(|helper| {
            let search = Search::new(&helper, &cache.words());
            let Models { meaning, letters } = models;
            let meanings = meaning.map(|model| Meanings::new(&helper, model, cache.meanings()));
            let (keeper, is_alone) = (Mutex::default(), RwLock::default());
            Arc::new(Both { helper, search, meanings, letters, keeper, is_alone })
        });
        let new = Progress::default;
        Self { cache, progress: new(), learning: new(), reading: new(), helper }
    }

    pub fn meanings(&self) -> Option<&Meanings> {
        self.helper.as_deref()?.meanings.as_ref()
    }

    pub fn search(&self) -> Option<&Search> {
        self.helper.as_deref().map(|both| &both.search)
    }

    pub fn helper(&self) -> Option<Helper> {
        self.helper.as_deref().map(|both| both.helper.clone())
    }

    /// The program that reads pictures, and its models.
    pub fn letters(&self) -> Option<(&Helper, &Path)> {
        let both = self.helper.as_deref()?;
        Some((&both.helper, both.letters.as_deref()?))
    }

    /// Keeps what is written in a picture. Not if the file is gone since then, or the search: then
    /// it begins again with all files.
    pub async fn keep_writing(
        &self,
        db: &Db,
        drive: Uuid,
        content: &OnDisk,
        text: &str,
    ) -> Result<()> {
        let Some(both) = &self.helper else { return Ok(()) };
        let _keeper = both.keeper.lock().await;
        if self.cache.has_words() && reading::is_waiting(db, content.id).await? {
            if !text.is_empty() {
                both.search.add(&drive.to_string(), &content.hash, text).await?;
                both.search.save().await?;
            }
            reading::done(db, content.id, Some(text)).await?;
        }
        Ok(())
    }

    /// Looks at everything that nobody has looked at yet, for ever.
    pub async fn run(self, db: Db, disk: Disk) {
        let Some(both) = self.helper else {
            tracing::warn!("raff-helper is not installed: no small pictures, no search in files");
            return;
        };
        let (cache, progress) = (self.cache, self.progress);
        let mut work = Work { both, cache, progress, db, disk, is_ready: false, is_careful: false };
        let mut pause = 1;
        loop {
            match work.all().await {
                Ok(is_everything) => {
                    if is_everything {
                        work.progress.rest();
                    }
                    (work.is_ready, work.is_careful) = (true, false);
                    pause = 1; // asking for new files is cheap
                }
                Err(error) => {
                    tracing::error!(%error, "looking inside files stopped, trying again");
                    let went_on = work.progress.trouble(error.to_string());
                    // Whatever was kept and not saved is looked at again.
                    (work.is_ready, work.is_careful) = (false, true);
                    pause = if went_on { 2 } else { (pause * 2).min(300) };
                }
            }
            sleep(Duration::from_secs(pause)).await;
        }
    }
}

#[derive(Clone)]
struct Work {
    both: Arc<Both>,
    cache: Cache,
    progress: Progress,
    db: Db,
    disk: Disk,
    /// The folder is there, and what the index has is what the database says.
    is_ready: bool,
    /// After trouble, one file after the other: then it is clear which one it was.
    is_careful: bool,
}

impl Work {
    /// Was that really everything, or only what it did in a while?
    async fn all(&self) -> Result<bool> {
        let _keeper = self.both.keeper.lock().await;
        if !self.is_ready || !self.cache.has_words() {
            self.cache.prepare().await?;
            self.is_the_index_new().await?;
        }
        self.forget().await?;
        let together = if self.is_careful { 1 } else { TOGETHER };
        let began = Instant::now();
        // Each of them goes on by itself, also while this one here waits for the database.
        let mut running = JoinSet::new();
        let (mut busy, mut seen) = (Vec::new(), Vec::new());
        let mut written = Instant::now();
        loop {
            while running.len() < together && began.elapsed() < A_WHILE {
                // Every time the newest: whoever adds a photo now does not wait for all the old ones.
                let Some((drive, content)) = looking::next(&self.db, &busy).await? else { break };
                if !self.cache.has_room()? {
                    return Err("There is no room left on the disk for small pictures.".into());
                }
                self.progress.begin();
                busy.push(content.id);
                running.spawn(self.clone().one(drive, content));
            }
            match timeout(MOMENT, running.join_next()).await {
                Ok(Some(one)) => {
                    let (id, one) = one??;
                    if one.is_none() {
                        busy.retain(|busy| *busy != id);
                    }
                    seen.extend(one);
                    if written.elapsed() < MOMENT {
                        continue;
                    }
                }
                Ok(None) if seen.is_empty() => {
                    let is_everything = began.elapsed() < A_WHILE;
                    if is_everything {
                        self.both.search.rest().await;
                    }
                    return Ok(is_everything);
                }
                Ok(None) | Err(_) => {}
            }
            if !seen.is_empty() {
                self.write_down(&seen).await?;
                self.progress.done(seen.len(), seen.len() as i64);
                busy.retain(|id| seen.iter().all(|seen| seen.id != *id));
                seen.clear();
            }
            written = Instant::now();
        }
    }

    /// Then all files have to be read again: it is empty, or the database is from a backup and does
    /// not know what happened after that.
    async fn is_the_index_new(&self) -> Result<()> {
        let name = self.both.search.name().await? + "-" + &settings::database(&self.db).await?;
        if settings::get::<String>(&self.db, "words").await?.as_ref() != Some(&name) {
            looking::all_again(&self.db).await?;
            settings::set(&self.db, "words", name).await?;
        }
        Ok(())
    }

    /// Words and pictures of files that are gone go too.
    async fn forget(&self) -> Result<()> {
        loop {
            let gone = looking::forgotten(&self.db).await?;
            if gone.is_empty() {
                return Ok(());
            }
            for content in gone.iter().filter(|content| !content.is_elsewhere) {
                self.cache.remove(&content.hash).await?;
            }
            let keys = gone.iter().filter(|content| !content.is_back);
            let keys: Vec<_> = keys
                .map(|content| search::key(&content.drive.to_string(), &content.hash))
                .collect();
            self.both.search.remove(&keys).await?;
            self.both.search.save().await?;
            // Nobody can find them any more, and it is only numbers. So new files do not wait for it.
            if let Some(meanings) = &self.both.meanings
                && let Err(error) = meanings.remove(&keys).await
            {
                tracing::warn!(%error, "what some deleted files were about is still on the disk");
            }
            let ids: Vec<_> = gone.iter().map(|content| content.id).collect();
            looking::cleaned(&self.db, &ids).await?;
        }
    }

    /// First the words are safe, and then the database may say so.
    async fn write_down(&self, seen: &[Seen]) -> Result<()> {
        self.both.search.save().await?;
        self.tell(seen).await
    }

    async fn tell(&self, seen: &[Seen]) -> Result<()> {
        looking::say_what_they_are(&self.db, seen).await?;
        let mut tx = self.db.begin().await?;
        looking::done(&mut tx, seen).await?;
        Ok(tx.commit().await?)
    }

    /// Its ID, and what was seen: nothing if the disk lost it. When it is back, it is a new one again.
    async fn one(self, drive: Uuid, content: OnDisk) -> Result<(i64, Option<Seen>)> {
        let mut inside = {
            let _together = self.both.is_alone.read().await;
            self.look(&content, MEMORY).await?
        };
        if inside.as_ref().is_some_and(|inside| inside.needs_more) {
            let _alone = self.both.is_alone.write().await;
            inside = self.look(&content, MORE_MEMORY).await?;
        }
        let Some(Inside { kind, mut text, mut small, large, problem, exactly, .. }) = inside else {
            return Ok((content.id, None));
        };
        if let Some(why) = &problem {
            tracing::info!(content = content.id, exactly, "a file cannot be read: {why}");
        }
        let is_office = matches!(kind.as_deref(), Some("doc" | "sheet"));
        if is_office && problem.is_none() {
            let _alone = self.both.is_alone.write().await;
            // Without a picture nothing is wrong with it. Some are too strange to be drawn.
            let place = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
            let file = self.disk.alone(&content.path, place.0, place.1).await?;
            small = self.both.helper.cover(file, COVER).await?;
        }
        if matches!(kind.as_deref(), Some("picture" | "pdf"))
            && text.as_ref().is_none_or(String::is_empty)
        {
            text = reading::written(&self.db, &content.hash).await?;
        }
        if let Some(text) = &text {
            self.keep(drive, &content, text).await?;
        }
        let seen = Seen {
            id: content.id,
            has_words: text.is_some_and(|text| !text.is_empty()),
            kind: kind.and_then(|kind| serde_json::from_value(kind.into()).ok()),
            has_small: small.is_some(),
            has_large: large.is_some(),
            note: problem,
        };
        for (size, picture) in [(Size::Small, small), (Size::Large, large)] {
            if let Some(webp) = picture {
                self.cache.save(&content.hash, size, webp).await?;
            }
        }
        Ok((content.id, Some(seen)))
    }

    async fn keep(&self, drive: Uuid, content: &OnDisk, text: &str) -> Result<()> {
        let (search, drive) = (&self.both.search, &drive.to_string());
        if !self.is_careful {
            return Ok(search.add(drive, &content.hash, text).await?);
        }
        let add = async || {
            search.add(drive, &content.hash, text).await?;
            search.save().await
        };
        if add().await.is_ok() {
            return Ok(());
        }
        self.is_the_index_new().await?;
        search.save().await?;
        let Err(error) = add().await else { return Ok(()) };
        // Without this text everything works, so it is not a full disk. It would stop all others
        // for ever.
        let note = Some("The search cannot keep its words.".into());
        self.tell(&[Seen { id: content.id, note, ..Seen::default() }]).await?;
        Err(error.into())
    }

    async fn look(&self, content: &OnDisk, megabytes: u32) -> Result<Option<Inside>> {
        let (position, bytes) = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
        match self.disk.alone(&content.path, position, bytes).await {
            Ok(file) => Ok(Some(self.both.helper.look(file, megabytes).await?)),
            Err(error) if is_intact(&self.db, &self.disk, content).await? => Err(error.into()),
            Err(_) => {
                cleaning::damaged(&self.db, &[content]).await?;
                Ok(None)
            }
        }
    }
}
