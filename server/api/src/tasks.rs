//! What works in the background: how far it is, how fast, and what is in its way.

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axkit::prelude::*;
use raff_db::looking::{self, Failed};
use raff_db::{Db, actions, learning, reading, scanning};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

use crate::admin::fixed;
use crate::device::Admin;
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::{env, languages};

/// How it goes since this Raff started. A task writes it down, and an admin reads it.
#[derive(Clone, Default)]
pub struct Progress(Arc<Mutex<Now>>);

#[derive(Default)]
struct Now {
    /// The first of the files that it does without a pause, and how many since then.
    began: Option<Instant>,
    done: u32,
    /// How long that took, until the last of them.
    took: Duration,
    /// How much work these were. And all others, which took no time because it knew them already.
    work: i64,
    known: i64,
    trouble: Option<String>,
}

impl Progress {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin(&self) {
        self.now().began.get_or_insert_with(Instant::now);
    }

    /// `work`: in the same measure as what is left.
    pub fn done(&self, files: usize, work: i64) {
        let mut now = self.now();
        now.done = now.done.saturating_add(u32::try_from(files).unwrap_or(u32::MAX));
        now.work += work;
        now.took = now.began.map_or(Duration::ZERO, |began| began.elapsed());
        now.trouble = None;
    }

    pub fn known(&self, work: i64) {
        self.now().known += work;
    }

    /// Nothing is left to do.
    pub fn rest(&self) {
        *self.now() = Now::default();
    }

    /// It stopped, and tries again in a moment. Did it do anything before that?
    pub fn trouble(&self, why: String) -> bool {
        mem::replace(&mut *self.now(), Now { trouble: Some(why), ..Now::default() }).done > 0
    }

    pub fn show(&self, left: i64, work: i64, failed: i64) -> Task {
        let now = self.now();
        let seconds = now.took.as_secs_f64();
        // After a few files, nobody knows how fast it is.
        let is_known = now.done > 10 && left > 0 && seconds > 1.0;
        let over = now.work + now.known;
        Task {
            left,
            done: now.done,
            part: (over > 0 && left > 0).then(|| over as f64 / (over + work) as f64),
            per_minute: is_known.then(|| f64::from(now.done) / seconds * 60.0),
            seconds_left: is_known.then(|| work as f64 / now.work as f64 * seconds),
            failed,
            trouble: now.trouble.clone(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    /// So many files are waiting for it.
    left: i64,
    /// So many it did, since nothing was left the last time.
    done: u32,
    /// How much of the work is done, from 0 to 1. Long files are more work, so this is not `done` of all.
    part: Option<f64>,
    per_minute: Option<f64>,
    seconds_left: Option<f64>,
    /// So many files it could not read.
    failed: i64,
    /// Why nothing goes on right now.
    #[serde(serialize_with = "languages::said")]
    trouble: Option<String>,
}

/// One that an admin can turn on and off.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct TaskWithSwitch {
    is_on: bool,
    /// An environment variable says so. Only there can it be changed.
    is_fixed: bool,
    /// So much is left, also while it is off.
    task: Task,
}

#[derive(Serialize, ToSchema)]
struct Tasks {
    /// The virus scanner. Nothing if there is none.
    scanning: Option<Task>,
    /// Reads all files for the search, and makes small pictures.
    looking: Option<Task>,
    /// Learns what they are about, for finding them with other words. Nothing if it cannot do that.
    learning: Option<TaskWithSwitch>,
    /// Reads what is written in scans and photos. Nothing if it cannot do that.
    reading: Option<TaskWithSwitch>,
}

#[get("/api/admin/tasks")]
async fn tasks(
    State(db): State<Db>,
    State(scanner): State<Scanning>,
    State(looking): State<Looking>,
    State(env): State<env::Search>,
    _: Admin,
) -> ApiResult<Json<Tasks>> {
    let mut tasks = Tasks { scanning: None, looking: None, learning: None, reading: None };
    if scanner.scanner.is_some() {
        let left = scanning::left(&db).await?;
        tasks.scanning = Some(scanner.progress.show(left, left, 0));
    }
    if looking.search().is_some() {
        let (left, failed) = looking::left(&db).await?;
        tasks.looking = Some(looking.progress.show(left, left, failed));
    }
    if looking.meanings().is_some() {
        let left = learning::left(&db).await?;
        tasks.learning = Some(TaskWithSwitch {
            is_on: learning::is_on(&db).await?,
            is_fixed: env.meaning.is_some(),
            task: looking.learning.show(left.files, left.work, 0),
        });
    }
    if looking.letters().is_some() {
        let left = reading::left(&db).await?;
        tasks.reading = Some(TaskWithSwitch {
            is_on: reading::is_on(&db).await?,
            is_fixed: env.read_pictures.is_some(),
            task: looking.reading.show(left, left, 0),
        });
    }
    Ok(Json(tasks))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct TurnTask {
    is_on: bool,
}

/// From now on, what is written in scans and photos is read, or not any more. What was read before can
/// still be found.
#[put("/api/admin/tasks/reading")]
async fn turn_reading(
    State(db): State<Db>,
    State(env): State<env::Search>,
    Admin(me): Admin,
    Json(TurnTask { is_on }): Json<TurnTask>,
) -> ApiResult<StatusCode> {
    env.read_pictures.is_none().then_some(()).ok_or_else(fixed)?;
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    reading::turn(&mut *tx, is_on).await?;
    let what = if is_on { actions::What::ReadingOn } else { actions::What::ReadingOff };
    actions::add(&mut *tx, me.who(), what, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// From now on, files can be found by what they are about, or not any more. What it learned is kept, so
/// turning it on again is quick.
#[put("/api/admin/tasks/learning")]
async fn turn_learning(
    State(db): State<Db>,
    State(env): State<env::Search>,
    Admin(me): Admin,
    Json(TurnTask { is_on }): Json<TurnTask>,
) -> ApiResult<StatusCode> {
    env.meaning.is_none().then_some(()).ok_or_else(fixed)?;
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    learning::turn(&mut *tx, is_on).await?;
    let what = if is_on { actions::What::LearningOn } else { actions::What::LearningOff };
    actions::add(&mut *tx, me.who(), what, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The files that could not be read, the newest first, at most 100. They can only be found by their
/// name.
#[get("/api/admin/tasks/failed")]
async fn failed(State(db): State<Db>, _: Admin) -> ApiResult<Json<Vec<Failed>>> {
    let mut failed = looking::failed(&db).await?;
    for one in &mut failed {
        one.why = languages::translated(mem::take(&mut one.why));
    }
    Ok(Json(failed))
}

/// Reads all of these again. A newer Raff may understand them.
#[post("/api/admin/tasks/failed")]
async fn try_again(State(db): State<Db>, _: Admin) -> ApiResult<StatusCode> {
    looking::try_again(&db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_files_take_longer() {
        let progress = Progress::default();
        progress.known(1_000);
        progress.now().began = Instant::now().checked_sub(Duration::from_mins(1));
        progress.done(60, 9_000);
        // Most of the files are done, but only a quarter of the work.
        let task = progress.show(20, 30_000, 0);
        assert_eq!(task.part, Some(0.25));
        assert_eq!(task.per_minute.map(f64::round), Some(60.0));
        assert_eq!(task.seconds_left.map(f64::round), Some(200.0));

        progress.rest();
        let task = progress.show(20, 30_000, 0);
        assert_eq!((task.part, task.seconds_left), (None, None));
    }
}
