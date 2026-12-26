//! Before an upload: which of these files are there already? So whoever closed the page in the middle
//! of 50,000 files picks the same folder again, and only the missing ones come.

use axkit::prelude::*;
use raff_db::access::Level;
use raff_db::{Db, saving};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, serde::rfc3339};
use uuid::Uuid;

use crate::bundles::way;
use crate::device::LoggedIn;
use crate::files::need_folder;

const MOST: usize = 5000;

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct OnDevice {
    /// Where it should go, such as `Trip/Day 1/boat.jpg`.
    path: String,
    bytes: i64,
    /// When it was changed on the device.
    #[serde(default, with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
}

/// Everything else in the list is not there.
#[derive(Serialize, ToSchema)]
struct Compared {
    /// These are there already, counted from 0: as many bytes, and changed at the same moment.
    same: Vec<i64>,
    /// Something else has the name of these.
    taken: Vec<i64>,
}

/// Compares up to 5000 files of a device with what is in this folder and below it.
#[post("/api/folders/{id}/compare")]
async fn compare(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(files): Json<Vec<OnDevice>>,
) -> ApiResult<Json<Compared>> {
    if files.len() > MOST {
        return Err(ApiError::bad_request(format!("At most {MOST} files at once.")));
    }
    need_folder(&db, &me, id, Level::View).await?;
    let (mut paths, mut bytes, mut changed_at) = (vec![], vec![], vec![]);
    for file in files {
        // The names as they would be saved. An impossible one is never there, just like an empty one.
        let path = way(&file.path).map(|(mut way, name)| {
            way.push(name);
            way.join("/")
        });
        paths.push(path.unwrap_or_default());
        bytes.push(file.bytes);
        changed_at.push(file.changed_at);
    }
    let there = saving::there(&db, id, &paths, &bytes, &changed_at).await?;
    let (same, taken): (Vec<_>, Vec<_>) = there.into_iter().partition(|there| there.is_same);
    let places = |all: Vec<saving::There>| all.iter().map(|there| there.at - 1).collect();
    Ok(Json(Compared { same: places(same), taken: places(taken) }))
}
