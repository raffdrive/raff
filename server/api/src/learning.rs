//! Learns what every file is about, when there is nothing else to do. The words come from the search,
//! so no file is opened again. The database keeps it for good, and the search has a copy.

use std::collections::HashMap;
use std::time::Duration;

use axkit::ApiResult;
use raff_core::meanings::{Known, Meanings};
use raff_core::search::key;
use raff_db::learning::{self, Unlearned};
use raff_db::{Db, looking, settings};
use tokio::time::{Instant, sleep};

use crate::cleaning::Result;
use crate::looking::Looking;

/// The helper takes so many pieces at once. Whoever asks something in the meantime waits for them.
const TOGETHER: usize = 2;
/// So long it learns before that is kept. Afterwards it can be found.
const A_WHILE: Duration = Duration::from_secs(5);
/// Reading new files goes first, but not for longer than this: somewhere, new ones come all day.
const PATIENCE: Duration = Duration::from_secs(10);
/// If nobody searches for so long, the helper ends.
const QUIET: Duration = Duration::from_mins(10);

/// What finds files by what they are about. Nothing if it is not installed, or an admin does not want it.
pub async fn meanings<'a>(looking: &'a Looking, db: &Db) -> ApiResult<Option<&'a Meanings>> {
    let Some(meanings) = looking.meanings() else { return Ok(None) };
    Ok(learning::is_on(db).await?.then_some(meanings))
}

/// Goes on for ever.
pub async fn run(looking: Looking, db: Db) {
    let Some(meanings) = looking.meanings() else {
        tracing::info!(
            "without the model for meanings, the search only finds the words themselves"
        );
        return;
    };
    let mut work = Work {
        looking: &looking,
        meanings,
        db,
        failed: HashMap::new(),
        is_ready: false,
        learned: Instant::now(),
    };
    let mut pause = 1;
    loop {
        match work.some().await {
            Ok(Now::Off) => {
                (pause, work.is_ready) = (1, false);
                looking.learning.rest();
                meanings.rest(Duration::ZERO).await;
            }
            Ok(Now::Finished) => {
                pause = 1;
                looking.learning.rest();
                meanings.rest(QUIET).await;
            }
            Ok(Now::Waiting) => pause = 1,
            Ok(Now::Busy) => pause = 0,
            Err(error) => {
                tracing::error!(%error, "learning what files are about stopped, trying again");
                let went_on = looking.learning.trouble(error.to_string());
                work.is_ready = false;
                pause = if went_on { 2 } else { (pause * 2).clamp(1, 300) };
            }
        }
        sleep(Duration::from_secs(pause)).await;
    }
}

enum Now {
    /// An admin does not want it.
    Off,
    Finished,
    /// New files are read first.
    Waiting,
    Busy,
}

struct Work<'a> {
    looking: &'a Looking,
    meanings: &'a Meanings,
    db: Db,
    /// How often it could not learn one of them.
    failed: HashMap<i64, u32>,
    /// The search has everything that the database knows.
    is_ready: bool,
    /// The last time that it learned something new.
    learned: Instant,
}

impl Work<'_> {
    async fn some(&mut self) -> Result<Now> {
        if !learning::is_on(&self.db).await? {
            return Ok(Now::Off);
        }
        if self.is_ready && !learning::is_waiting(&self.db).await? {
            return Ok(Now::Finished);
        }
        let model = self.prepare().await?;
        self.is_ready = true;
        let some = learning::next(&self.db, &model).await?;
        if some.is_empty() {
            return Ok(Now::Finished);
        }
        if !self.looking.cache.has_room()? {
            return Err("There is no room left on the disk for the search.".into());
        }
        let is_patient =
            self.learned.elapsed() < PATIENCE && looking::next(&self.db, &[]).await?.is_some();
        let (began, mut files, mut learned) = (Instant::now(), Vec::new(), Vec::new());
        let (mut new, mut work, mut known) = (0, 0, 0);
        for mut content in some {
            let about = match content.about.take() {
                Some(about) => {
                    known += content.work();
                    about
                }
                None if is_patient || began.elapsed() > A_WHILE => break,
                None => {
                    self.looking.learning.begin();
                    let about = self.learn(&content).await.inspect_err(|_| {
                        *self.failed.entry(content.id).or_default() += 1;
                    })?;
                    self.learned = Instant::now();
                    new += 1;
                    work += content.work();
                    about
                }
            };
            files.push(Known::new(&content.drive.to_string(), &content.hash, &about));
            learned.push((content.id, about));
        }
        if learned.is_empty() {
            return Ok(Now::Waiting);
        }
        // First it can be found, and then the database may say so.
        self.meanings.put(&files).await?;
        let done = learning::done(&self.db, &model, &learned).await?;
        // Somebody deleted these in the meantime.
        let gone = learned.iter().zip(&files).filter(|((id, _), _)| !done.contains(id));
        let gone: Vec<_> = gone.map(|(_, file)| file.key.clone()).collect();
        if !gone.is_empty() {
            self.meanings.remove(&gone).await?;
        }
        self.failed.retain(|id, _| !done.contains(id));
        self.looking.learning.known(known);
        self.looking.learning.done(new, work);
        Ok(Now::Busy)
    }

    /// The model that learns. If the search has a new index, it gets everything once more.
    async fn prepare(&self) -> Result<String> {
        let kept = self.meanings.name().await?;
        let name = format!("{}-{}", kept.name, settings::database(&self.db).await?);
        if settings::get::<String>(&self.db, "meanings").await?.as_ref() != Some(&name) {
            learning::all_again(&self.db).await?;
            settings::set(&self.db, "meanings", name).await?;
        }
        Ok(kept.model)
    }

    async fn learn(&self, content: &Unlearned) -> Result<Vec<u8>> {
        let mut about = Vec::new();
        if self.failed.get(&content.id).is_some_and(|times| *times > 2) {
            // It can still be found by its words. Otherwise it would stop all others for ever.
            tracing::warn!(content = content.id, "nobody can learn what this file is about");
            return Ok(about);
        }
        let Some(search) = self.looking.search() else { return Ok(about) };
        let pieces = search.cut(&key(&content.drive.to_string(), &content.hash)).await?;
        for some in pieces.chunks(TOGETHER) {
            about.extend(self.meanings.about(some).await?);
        }
        Ok(about)
    }
}
