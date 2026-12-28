//! Looks after Raff itself, and tells the admins when it needs help: once when it begins, and again
//! only if it gets worse.

use std::time::Duration;

use raff_core::disk::{Disk, Room};
use raff_db::news::{self, NewsKind};
use raff_db::{Db, settings};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::time::sleep;

use crate::cleaning::Result;
use crate::scanning::Scanning;

/// So often in a row the scanner must be gone. It is when somebody updates it, and that is no news.
const TIMES: u32 = 10;
const NAME: &str = "trouble";
const GB: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Fill {
    #[default]
    Fine,
    Low,
    Full,
}

/// What the admins know already. It is in the database, so a new start does not tell it again.
#[derive(Default, PartialEq, Clone, Copy, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Known {
    disk: Fill,
    damaged: i64,
    scanner_gone: bool,
}

pub struct Watch {
    pub db: Db,
    pub disk: Disk,
    pub scanning: Scanning,
}

impl Watch {
    pub async fn run(self) {
        let mut gone = 0;
        loop {
            let answers = self.scanning.answers();
            gone = if answers == Some(false) { gone + 1 } else { 0 };
            // Until it answers, it is as it was before this Raff started.
            let is_gone =
                if gone >= TIMES { Some(true) } else { answers.filter(|it| *it).map(|_| false) };
            if let Err(error) = self.look(is_gone).await {
                tracing::error!(%error, "cannot look after this Raff, trying again in a minute");
            }
            sleep(Duration::from_mins(1)).await;
        }
    }

    async fn look(&self, scanner_gone: Option<bool>) -> Result<()> {
        let known: Known = settings::get(&self.db, NAME).await?.unwrap_or_default();
        let now = Known {
            disk: fill(self.disk.room().await?, known.disk),
            damaged: news::damaged(&self.db).await?,
            scanner_gone: scanner_gone.unwrap_or(known.scanner_gone),
        };
        if now == known {
            return Ok(());
        }
        let mut tx = self.db.begin().await?;
        if now.disk > known.disk {
            let kind = if now.disk == Fill::Full { NewsKind::DiskFull } else { NewsKind::DiskLow };
            news::trouble(&mut *tx, kind, json!({})).await?;
        }
        if now.damaged > known.damaged {
            let count = now.damaged - known.damaged;
            news::trouble(&mut *tx, NewsKind::Damaged, json!({ "count": count })).await?;
        }
        if now.scanner_gone && !known.scanner_gone {
            news::trouble(&mut *tx, NewsKind::ScannerGone, json!({})).await?;
        }
        settings::set(&mut *tx, NAME, now).await?;
        Ok(tx.commit().await?)
    }
}

/// Low is less than a tenth of the disk, or 20 GB if that is less. It is fine again only with a good
/// part more. Otherwise a few files that come and go would tell it again and again. It is full before
/// the last byte, because the last file never fits exactly.
fn fill(room: Room, before: Fill) -> Fill {
    let low = (room.all / 10).min(20 * GB);
    let fine = if before == Fill::Fine { low } else { low / 4 * 5 };
    match room.free {
        free if free < low / 100 => Fill::Full,
        free if free < low / 10 && before == Fill::Full => Fill::Full,
        free if free < fine => Fill::Low,
        _ => Fill::Fine,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_before_it_is_too_late() {
        let of = |all: u64| move |free: u64| Room { free: free * GB, all: all * GB };
        let (small, big) = (of(100), of(8000));
        assert_eq!(fill(small(11), Fill::Fine), Fill::Fine);
        assert_eq!(fill(small(9), Fill::Fine), Fill::Low);
        assert_eq!(fill(big(21), Fill::Fine), Fill::Fine);
        assert_eq!(fill(big(19), Fill::Fine), Fill::Low);
        assert_eq!(fill(big(21), Fill::Low), Fill::Low, "a little more room changes nothing");
        assert_eq!(fill(big(26), Fill::Low), Fill::Fine);
        assert_eq!(fill(big(0), Fill::Low), Fill::Full);
        let almost = Room { free: GB / 10, all: 8000 * GB };
        assert_eq!(fill(almost, Fill::Low), Fill::Full);
        assert_eq!(fill(big(1), Fill::Full), Fill::Full);
        assert_eq!(fill(big(3), Fill::Full), Fill::Low);
    }
}
