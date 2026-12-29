//! What works in the background: how far it is, how fast, and what is in its way.

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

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
    trouble: Option<String>,
}

impl Progress {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin(&self) {
        self.now().began.get_or_insert_with(Instant::now);
    }

    pub fn done(&self, files: usize) {
        let mut now = self.now();
        now.done = now.done.saturating_add(u32::try_from(files).unwrap_or(u32::MAX));
        now.trouble = None;
    }

    /// Nothing is left to do.
    pub fn rest(&self) {
        *self.now() = Now::default();
    }

    /// It stopped, and tries again in a moment. Did it do anything before that?
    pub fn trouble(&self, why: String) -> bool {
        mem::replace(&mut *self.now(), Now { trouble: Some(why), ..Now::default() }).done > 0
    }

    pub fn show(&self, left: i64, failed: i64) -> Task {
        let now = self.now();
        let seconds = now.began.map_or(0.0, |began| began.elapsed().as_secs_f64());
        // After a few files, nobody knows how fast it is.
        let per_minute = (now.done > 10 && left > 0 && seconds > 1.0)
            .then(|| f64::from(now.done) / seconds * 60.0);
        Task { left, done: now.done, per_minute, failed, trouble: now.trouble.clone() }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    /// So many files are waiting for it.
    left: i64,
    /// So many are done, since nothing was left the last time.
    done: u32,
    per_minute: Option<f64>,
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
        tasks.scanning = Some(scanner.progress.show(scanning::left(&db).await?, 0));
    }
    if looking.search().is_some() {
        let (left, failed) = looking::left(&db).await?;
        tasks.looking = Some(looking.progress.show(left, failed));
    }
    if looking.meanings().is_some() {
        tasks.learning = Some(TaskWithSwitch {
            is_on: learning::is_on(&db).await?,
            is_fixed: env.meaning.is_some(),
            task: looking.learning.show(learning::left(&db).await?, 0),
        });
    }
    if looking.letters().is_some() {
        tasks.reading = Some(TaskWithSwitch {
            is_on: reading::is_on(&db).await?,
            is_fixed: env.read_pictures.is_some(),
            task: looking.reading.show(reading::left(&db).await?, 0),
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
