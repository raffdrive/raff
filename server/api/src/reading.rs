//! Reads what is written in scans and photos, if an admin wants that. It takes long, so it only happens
//! when no new file is waiting. Its words go to those of all other files.

use std::time::Duration;

use axkit::prelude::*;
use raff_core::disk::Disk;
use raff_db::cleaning::OnDisk;
use raff_db::{Db, actions, cleaning, looking, reading};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::sleep;

use crate::admin::fixed;
use crate::cleaning::{Result, is_intact};
use crate::device::Admin;
use crate::env;
use crate::looking::Looking;
use crate::tasks::Task;

/// A page of a scan, as large as it is drawn, and the models.
const MEMORY: u32 = 600;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub is_on: bool,
    /// An environment variable says so. Only there can it be changed.
    pub is_fixed: bool,
    /// So much is left, also while it is off.
    pub task: Task,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct TurnReading {
    is_on: bool,
}

/// From now on, what is written in scans and photos is read, or not any more. What was read before can
/// still be found.
#[put("/api/admin/tasks/reading")]
async fn turn_reading(
    State(db): State<Db>,
    State(env): State<env::Search>,
    Admin(me): Admin,
    Json(TurnReading { is_on }): Json<TurnReading>,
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

/// Goes on for ever.
pub async fn run(looking: Looking, db: Db, disk: Disk) {
    if looking.letters().is_none() {
        return;
    }
    let mut work = Work { looking: &looking, db, disk, busy: (0, 0) };
    let mut pause = 1;
    loop {
        match work.one().await {
            Ok(true) => pause = 0,
            Ok(false) => {
                looking.reading.rest();
                pause = 1;
            }
            Err(error) => {
                tracing::error!(%error, "reading what is written in pictures stopped, trying again");
                let went_on = looking.reading.trouble(error.to_string());
                pause = if went_on { 2 } else { (pause * 2).clamp(1, 300) };
            }
        }
        sleep(Duration::from_secs(pause)).await;
    }
}

struct Work<'a> {
    looking: &'a Looking,
    db: Db,
    disk: Disk,
    /// The one that it reads right now, and how often the helper died of it.
    busy: (i64, u32),
}

impl Work<'_> {
    /// Nothing if there is nothing to do right now.
    async fn one(&mut self) -> Result<bool> {
        let is_ready = self.looking.cache.has_words() && reading::is_on(&self.db).await?;
        if !is_ready || looking::next(&self.db, &[]).await?.is_some() {
            return Ok(false);
        }
        let Some((drive, content)) = reading::next(&self.db).await? else { return Ok(false) };
        if !self.looking.cache.has_room()? {
            return Err("There is no room left on the disk for the search.".into());
        }
        self.looking.reading.begin();
        if self.busy.0 != content.id {
            self.busy = (content.id, 0);
        }
        if self.busy.1 == 3 {
            // Otherwise it would stop all others for ever.
            tracing::warn!(content = content.id, "nobody can read what is written here");
            reading::done(&self.db, content.id, false).await?;
            return Ok(true);
        }
        self.busy.1 += 1;
        let Some(text) = self.read(&content).await? else { return Ok(true) };
        self.looking.keep_writing(&self.db, drive, &content, &text).await?;
        self.looking.reading.done(1);
        Ok(true)
    }

    /// Nothing if the disk lost it.
    async fn read(&mut self, content: &OnDisk) -> Result<Option<String>> {
        let Some((helper, letters)) = self.looking.letters() else { return Ok(None) };
        let (position, bytes) = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
        match self.disk.alone(&content.path, position, bytes).await {
            Ok(file) => {
                let read = helper.read_picture(file, MEMORY, letters).await;
                // It is not because of this file.
                let inside = read.inspect_err(|_| self.busy.1 = 0)?;
                if inside.needs_more {
                    return Err("The program that reads pictures stopped.".into());
                }
                if let Some(why) = inside.problem {
                    // It has a small picture and can be opened, so nobody needs to know.
                    tracing::info!(content = content.id, inside.exactly, "not read: {why}");
                }
                Ok(Some(inside.text.unwrap_or_default()))
            }
            Err(error) if is_intact(&self.db, &self.disk, content).await? => Err(error.into()),
            Err(_) => {
                cleaning::damaged(&self.db, &[content]).await?;
                Ok(None)
            }
        }
    }
}
