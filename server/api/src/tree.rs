//! The folders of an upload. The ones with a file in them would be made with that file, but nobody
//! would tell that an empty one is missing.

use axkit::prelude::*;
use raff_db::Db;
use serde::Serialize;
use uuid::Uuid;

use crate::bundles::names;
use crate::device::LoggedIn;
use crate::saving::save_folders;

const MOST: usize = 5000;

#[derive(Serialize, ToSchema)]
struct Tree {
    /// So many were not there before.
    new: usize,
    failed: Vec<NotMade>,
}

#[derive(Serialize, ToSchema)]
struct NotMade {
    /// Which of the asked ones it is, counted from 0.
    at: usize,
    #[serde(serialize_with = "crate::languages::said")]
    why: String,
}

/// Makes up to 5000 folders with all folders above them, such as `Trip/Day 1`. What is there already
/// stays as it is.
#[post("/api/folders/{id}/tree")]
async fn add_tree(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(paths): Json<Vec<String>>,
) -> ApiResult<Json<Tree>> {
    if paths.len() > MOST {
        return Err(ApiError::bad_request(format!("At most {MOST} folders at once.")));
    }
    let (mut ways, mut places, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for (at, path) in paths.iter().enumerate() {
        match names(path) {
            Some(way) => {
                ways.push(way);
                places.push(at);
            }
            None => failed.push(NotMade { at, why: "No folder can have this name.".into() }),
        }
    }
    let (new, missing) = save_folders(&db, &me, id, &ways).await?;
    let missing = missing.into_iter();
    failed.extend(missing.filter_map(|(at, why)| Some(NotMade { at: *places.get(at)?, why })));
    Ok(Json(Tree { new, failed }))
}
