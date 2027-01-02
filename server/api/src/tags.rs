//! Tags: my own words on files and folders, across all folders. Nobody else sees them.

use axkit::prelude::*;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::lists::Found;
use raff_db::tags::{self, Renamed, Tag};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::need;
use crate::lists::all;

/// More would not fit into any list to choose from.
pub const MOST: i64 = 200;
const LONGEST: usize = 50;

/// All my tags, by name.
#[get("/api/tags")]
async fn my_tags(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<Tag>>> {
    Ok(Json(tags::list(&db, me.session.person).await?))
}

#[derive(Deserialize, ToSchema)]
struct TagName {
    name: String,
}

#[derive(Serialize, ToSchema)]
struct NewTag {
    id: Uuid,
}

pub fn checked(name: &str) -> ApiResult<&str> {
    let name = name.trim();
    let is_good = (1..=LONGEST).contains(&name.chars().count()) && !name.contains(char::is_control);
    let text = || ApiError::bad_request(format!("A tag has 1 to {LONGEST} characters."));
    is_good.then_some(name).ok_or_else(text)
}

fn no_tag() -> ApiError {
    ApiError::not_found("You have no such tag any more.")
}

/// Makes a tag. If I have one with this name already, it is that one.
#[post("/api/tags")]
async fn add_tag(
    State(db): State<Db>,
    me: LoggedIn,
    Json(new): Json<TagName>,
) -> ApiResult<Json<NewTag>> {
    let id = tags::add(&db, me.session.person, checked(&new.name)?, MOST).await?;
    let too_many = || ApiError::conflict(format!("You can have {MOST} tags."));
    Ok(Json(NewTag { id: id.ok_or_else(too_many)? }))
}

#[patch("/api/tags/{id}")]
async fn rename_tag(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(new): Json<TagName>,
) -> ApiResult<StatusCode> {
    match tags::rename(&db, me.session.person, id, checked(&new.name)?).await? {
        Renamed::Yes => Ok(StatusCode::NO_CONTENT),
        Renamed::Gone => Err(no_tag()),
        Renamed::Taken => Err(ApiError::conflict("You have another tag with this name.")),
    }
}

/// Takes a tag off everything and forgets it. The files stay as they are.
#[delete("/api/tags/{id}")]
async fn remove_tag(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    tags::remove(&db, me.session.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Everything with this tag, the last one first.
#[get("/api/tags/{id}/items")]
async fn tagged(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Found>>> {
    all(&db, &me, tags::with(&db, me.session.person, id).await).await
}

#[put("/api/tags/{id}/items/{item}")]
async fn tag_item(
    State(db): State<Db>,
    me: LoggedIn,
    Path((id, item)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    need(&db, &me, item, Level::View).await?;
    let is_there = tags::put_on(&db, me.session.person, id, item).await?.is_some();
    is_there.then_some(StatusCode::NO_CONTENT).ok_or_else(no_tag)
}

#[delete("/api/tags/{id}/items/{item}")]
async fn untag_item(
    State(db): State<Db>,
    me: LoggedIn,
    Path((id, item)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    tags::take_off(&db, me.session.person, id, item).await?;
    Ok(StatusCode::NO_CONTENT)
}
