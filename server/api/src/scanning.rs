//! Virus scanning, always after saving. An upload never waits for it, and if the scanner is gone,
//! everything else goes on.

use std::time::Duration;

use axkit::prelude::*;
use raff_core::disk::Disk;
use raff_core::scanner::{Scanner, Verdict};
use raff_db::actions::{self, What, Who};
use raff_db::files::Stored;
use raff_db::scanning::{self, Scan, Unscanned};
use raff_db::{Db, Error};
use futures_util::{StreamExt, stream};
use tokio::time::sleep;

/// So many at once.
const TOGETHER: usize = 4;

/// Switched off if there is no scanner.
#[derive(Clone)]
pub struct Scanning(pub Option<Scanner>);

impl Scanning {
    /// My own files open at once: they come from my own device. Everybody else waits for the scan.
    pub fn may_open(&self, file: &Stored) -> ApiResult<()> {
        let wait = match file.scan {
            Some(Scan::Infected) => return Err(ApiError::forbidden("This file has a virus.")),
            Some(Scan::Clean) => return Ok(()),
            Some(Scan::NotScannable) => "The virus scanner cannot look into this file.",
            None if self.0.is_none() => return Ok(()),
            None => "This file is not scanned for viruses yet. Try again in a moment.",
        };
        if file.is_mine { Ok(()) } else { Err(ApiError::forbidden(wait)) }
    }

    /// Scans everything that is not scanned yet, for ever.
    pub async fn run(self, db: Db, disk: Disk) {
        let Some(scanner) = &self.0 else { return };
        loop {
            let pause = match scan_all(scanner, &db, &disk).await {
                Ok(true) => 1, // asking for new files is cheap
                Ok(false) => {
                    tracing::warn!(address = scanner.0, "the virus scanner does not answer");
                    5
                }
                Err(error) => {
                    tracing::error!(%error, "scanning stopped, trying again");
                    5
                }
            };
            sleep(Duration::from_secs(pause)).await;
        }
    }
}

/// False if the scanner is gone.
async fn scan_all(scanner: &Scanner, db: &Db, disk: &Disk) -> Result<bool, Error> {
    let mut before = i64::MAX;
    loop {
        let next = scanning::next(db, before, 100).await?;
        let Some(last) = next.last() else { return Ok(true) };
        before = last.id;
        let scans: Vec<_> = next.iter().map(|it| scan_one(scanner, db, disk, it)).collect();
        let mut scans = stream::iter(scans).buffer_unordered(TOGETHER);
        while let Some(is_there) = scans.next().await {
            if !is_there? {
                return Ok(false);
            }
        }
    }
}

async fn scan_one(
    scanner: &Scanner,
    db: &Db,
    disk: &Disk,
    content: &Unscanned,
) -> Result<bool, Error> {
    let Some(verdict) = ask(scanner, disk, content).await else { return Ok(false) };
    let scan = match verdict {
        Verdict::Clean => Scan::Clean,
        Verdict::Infected => Scan::Infected,
        Verdict::NotScannable => Scan::NotScannable,
    };
    let mut tx = db.begin().await?;
    let files = scanning::done(&mut tx, content.id, scan).await?;
    if scan == Scan::Infected {
        tracing::warn!(files = files.len(), "a file has a virus");
        for (drive, file) in files {
            let (nobody, what) = (Who::default(), What::VirusFound);
            actions::add_files(&mut *tx, nobody, what, drive, &[file], &[String::new()]).await?;
        }
    }
    tx.commit().await?;
    Ok(true)
}

/// Nothing if the scanner is gone: the file stays waiting. If the scanner is there but fails three
/// times, it is the fault of this file. That never counts as clean.
async fn ask(scanner: &Scanner, disk: &Disk, content: &Unscanned) -> Option<Verdict> {
    let (position, bytes) = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
    for _ in 0..3 {
        let scan = async { scanner.scan(disk.read(&content.path, position, bytes).await?).await };
        match scan.await {
            Ok(verdict) => return Some(verdict),
            Err(error) => tracing::warn!(%error, on_disk = content.path, "a scan failed"),
        }
        if !scanner.is_there().await {
            return None;
        }
    }
    Some(Verdict::NotScannable)
}
