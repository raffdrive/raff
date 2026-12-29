//! Learns what every file is about, when there is nothing else to do. The words come from the search,
//! so no file is opened again.

use std::time::Duration;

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
        busy: None,
        is_ready: false,
        learned: Instant::now(),
    };
    let mut pause = 1;
    loop {
        match work.some().await {
            Ok(is_everything) => {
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
    /// The one that it learns right now, and how often it began with that.
    busy: Option<(i64, u32)>,
    is_ready: bool,
    /// The last time that it learned something.
    learned: Instant,
}

impl Work<'_> {
    /// Was that everything?
    async fn some(&mut self) -> Result<bool> {
        if !self.is_ready {
            self.is_the_index_new().await?;
            self.is_ready = true;
        }
        if learning::next(&self.db, &[]).await?.is_none() {
            return Ok(true);
        }
        if self.learned.elapsed() < PATIENCE && looking::next(&self.db, &[]).await?.is_some() {
            return Ok(false);
        }
        if !self.looking.cache.has_room()? {
            return Err("There is no room left on the disk for the search.".into());
        }
        let process = self.meanings.name().await?;
        let (began, mut learned) = (Instant::now(), Vec::new());
        self.looking.learning.begin();
        while began.elapsed() < A_WHILE {
            let Some(content) = learning::next(&self.db, &learned).await? else { break };
            self.learn(&content, &process).await?;
            learned.push(content.id);
        }
        // First it is safe, and then the database may say so.
        same(&self.meanings.save().await?, &process)?;
        learning::done(&self.db, &learned).await?;
        self.busy = None;
        self.learned = Instant::now();
        self.looking.learning.done(learned.len());
        Ok(false)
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

    async fn learn(&mut self, content: &Unlearned, process: &Kept) -> Result<()> {
        let times = self.busy.filter(|(id, _)| *id == content.id).map_or(1, |(_, times)| times + 1);
        self.busy = Some((content.id, times));
        if times > 3 {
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
