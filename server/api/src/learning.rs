//! Learns what every file is about, when there is nothing else to do. The words come from the search,
//! so no file is opened again.

use std::collections::HashMap;
use std::time::Duration;

use axkit::ApiResult;
use raff_core::meanings::{Kept, Meanings};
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
            Ok(None) => {
                // What it learned stays: to learn it again would take long.
                (pause, work.is_ready) = (1, false);
                looking.learning.rest();
                meanings.rest(Duration::ZERO).await;
            }
            Ok(Some(is_everything)) => {
                pause = 1;
                if is_everything {
                    looking.learning.rest();
                    meanings.rest(QUIET).await;
                }
            }
            Err(error) => {
                tracing::error!(%error, "learning what files are about stopped, trying again");
                let went_on = looking.learning.trouble(error.to_string());
                work.is_ready = false;
                pause = if went_on { 2 } else { (pause * 2).min(300) };
            }
        }
        sleep(Duration::from_secs(pause)).await;
    }
}

struct Work<'a> {
    looking: &'a Looking,
    meanings: &'a Meanings,
    db: Db,
    /// How often it could not learn one of them.
    failed: HashMap<i64, u32>,
    is_ready: bool,
    /// The last time that it learned something.
    learned: Instant,
}

impl Work<'_> {
    /// Was that everything? Nothing if an admin does not want it.
    async fn some(&mut self) -> Result<Option<bool>> {
        if !learning::is_on(&self.db).await? {
            return Ok(None);
        }
        if !self.is_ready {
            self.is_the_index_new().await?;
            self.is_ready = true;
        }
        if learning::next(&self.db, &[]).await?.is_none() {
            return Ok(Some(true));
        }
        if self.learned.elapsed() < PATIENCE && looking::next(&self.db, &[]).await?.is_some() {
            return Ok(Some(false));
        }
        if !self.looking.cache.has_room()? {
            return Err("There is no room left on the disk for the search.".into());
        }
        let process = self.meanings.name().await?;
        let (began, mut learned) = (Instant::now(), Vec::new());
        self.looking.learning.begin();
        while began.elapsed() < A_WHILE {
            let known: Vec<_> = learned.iter().map(|it: &Unlearned| it.id).collect();
            let Some(content) = learning::next(&self.db, &known).await? else { break };
            if let Err(error) = self.learn(&content, &process).await {
                *self.failed.entry(content.id).or_default() += 1;
                return Err(error);
            }
            learned.push(content);
        }
        // First it is safe, and then the database may say so.
        same(&self.meanings.save().await?, &process)?;
        let ids: Vec<_> = learned.iter().map(|content| content.id).collect();
        let done = learning::done(&self.db, &ids).await?;
        // Somebody deleted these in the meantime.
        let gone = learned.iter().filter(|content| !done.contains(&content.id));
        let gone: Vec<_> = gone.map(|it| key(&it.drive.to_string(), &it.hash)).collect();
        if !gone.is_empty() {
            self.meanings.remove(&gone).await?;
        }
        self.failed.retain(|id, _| !ids.contains(id));
        self.learned = Instant::now();
        self.looking.learning.done(learned.len());
        Ok(Some(false))
    }

    /// Then all files have to be learned again.
    async fn is_the_index_new(&self) -> Result<()> {
        let kept = self.meanings.name().await?;
        let name = format!("{}-{}", kept.name, settings::database(&self.db).await?);
        if settings::get::<String>(&self.db, "meanings").await?.as_ref() != Some(&name) {
            learning::all_again(&self.db).await?;
            settings::set(&self.db, "meanings", name).await?;
        }
        Ok(())
    }

    async fn learn(&self, content: &Unlearned, process: &Kept) -> Result<()> {
        if self.failed.get(&content.id).is_some_and(|times| *times > 2) {
            // It can still be found by its words. Otherwise it would stop all others for ever.
            tracing::warn!(content = content.id, "nobody can learn what this file is about");
            return Ok(());
        }
        let Some(search) = self.looking.search() else { return Ok(()) };
        let drive = content.drive.to_string();
        let pieces = search.cut(&key(&drive, &content.hash)).await?;
        for (number, some) in pieces.chunks(TOGETHER).enumerate() {
            let kept = self.meanings.add(&drive, &content.hash, some, number == 0).await?;
            same(&kept, process)?;
        }
        Ok(())
    }
}

/// If it is another process, what was learned before and not saved is gone.
fn same(kept: &Kept, process: &Kept) -> Result<()> {
    if kept == process { Ok(()) } else { Err("The search had to start again.".into()) }
}
