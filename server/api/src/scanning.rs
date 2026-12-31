//! Virus scanning, always after saving. An upload never waits for it, and if the scanner is gone,
//! everything else goes on.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axkit::prelude::*;
use futures_util::{StreamExt, stream};
use raff_core::disk::Disk;
use raff_core::scanner::{Scanner, Verdict};
use raff_db::actions::{self, What, Who};
use raff_db::cleaning::{self, OnDisk};
use raff_db::files::Stored;
use raff_db::scanning::{self, Scan};
use raff_db::{Db, news};
use tokio::time::sleep;

use crate::cleaning::{Result, is_intact};
use crate::tasks::Progress;

/// So many at once.
const TOGETHER: usize = 4;

#[derive(Clone, Default)]
pub struct Scanning {
    /// Switched off if there is none.
    pub scanner: Option<Scanner>,
    pub progress: Progress,
    /// Nothing until it was asked for the first time.
    answers: Arc<Mutex<Option<bool>>>,
}

impl Scanning {
    pub fn with(scanner: Option<Scanner>) -> Self {
        Self { scanner, ..Self::default() }
    }

    /// What I uploaded opens at once: it comes from my own device. Everybody else waits for the scan.
    /// What the scanner cannot look into, such as a locked zip, opens too. The app shows a warning.
    pub fn may_open(&self, file: &Stored) -> ApiResult<()> {
        match file.scan {
            Some(Scan::Infected) => Err(ApiError::forbidden("This file has a virus.")),
            Some(Scan::Clean | Scan::NotScannable) => Ok(()),
            None if file.is_mine || self.scanner.is_none() => Ok(()),
            None => {
                let text = "This file is not scanned for viruses yet. Try again in a moment.";
                Err(ApiError::forbidden(text))
            }
        }
    }

    /// Did the scanner answer the last time? Nothing if this Raff did not ask it yet.
    pub fn answers(&self) -> Option<bool> {
        *self.answers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Scans everything that is not scanned yet, for ever.
    pub async fn run(self, db: Db, disk: Disk) {
        let Some(scanner) = &self.scanner else { return };
        loop {
            let pause = match self.scan_all(scanner, &db, &disk).await {
                Ok(true) => {
                    self.progress.rest();
                    1 // asking for new files is cheap
                }
                Ok(false) => {
                    tracing::warn!(address = scanner.0, "the virus scanner does not answer");
                    self.progress.trouble(format!("Nothing answers at {}.", scanner.0));
                    5
                }
                Err(error) => {
                    tracing::error!(%error, "scanning stopped, trying again");
                    self.progress.trouble(error.to_string());
                    5
                }
            };
            sleep(Duration::from_secs(pause)).await;
        }
    }

    /// False if the scanner is gone.
    async fn scan_all(&self, scanner: &Scanner, db: &Db, disk: &Disk) -> Result<bool> {
        loop {
            // Only a few, and then the newest again: whoever opens a new file does not wait for all
            // the old ones.
            let next = scanning::next(db, 2 * TOGETHER as i64).await?;
            if next.is_empty() {
                return Ok(true);
            }
            self.progress.begin();
            let scans: Vec<_> = next.iter().map(|it| scan_one(scanner, db, disk, it)).collect();
            let mut scans = stream::iter(scans).buffer_unordered(TOGETHER);
            while let Some(is_there) = scans.next().await {
                let is_there = is_there?;
                *self.answers.lock().unwrap_or_else(PoisonError::into_inner) = Some(is_there);
                if !is_there {
                    return Ok(false);
                }
                self.progress.done(1, 1);
            }
        }
    }
}

async fn scan_one(scanner: &Scanner, db: &Db, disk: &Disk, content: &OnDisk) -> Result<bool> {
    let scan = match ask(scanner, disk, content).await {
        None => return Ok(false),
        Some(Ok(Verdict::Clean)) => Scan::Clean,
        Some(Ok(Verdict::Infected)) => Scan::Infected,
        Some(Ok(Verdict::NotScannable)) => Scan::NotScannable,
        Some(Err(_)) if is_intact(db, disk, content).await? => Scan::NotScannable,
        Some(Err(_)) => {
            // The disk lost it. That says nothing about a virus.
            cleaning::damaged(db, &[content]).await?;
            return Ok(true);
        }
    };
    let mut tx = db.begin().await?;
    let files = scanning::done(&mut tx, content.id, scan).await?;
    if scan == Scan::Infected {
        tracing::warn!(files = files.len(), "a file has a virus");
        for (drive, file) in files {
            let (nobody, what) = (Who::default(), What::VirusFound);
            actions::add_all(&mut *tx, nobody, what, drive, &[file]).await?;
            news::virus(&mut *tx, file).await?;
        }
    }
    tx.commit().await?;
    Ok(true)
}

/// Nothing if the scanner is gone: the file stays waiting. If the scanner is there but fails three
/// times, it is the fault of this file. That never counts as clean.
async fn ask(scanner: &Scanner, disk: &Disk, content: &OnDisk) -> Option<io::Result<Verdict>> {
    let (position, bytes) = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
    let mut tries = 0;
    loop {
        let scan = async { scanner.scan(disk.read(&content.path, position, bytes).await?).await };
        let error = match scan.await {
            Ok(verdict) => return Some(Ok(verdict)),
            Err(error) => error,
        };
        tracing::warn!(%error, on_disk = content.path, "a scan failed");
        if !scanner.is_there().await {
            return None;
        }
        tries += 1;
        if tries == 3 {
            return Some(Err(error));
        }
    }
}
