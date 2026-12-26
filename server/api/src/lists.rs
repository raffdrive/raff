//! Lists that are not a folder: shared with me, starred, opened last, and the search.

use axkit::prelude::*;
use raff_db::access::Level;
use raff_db::lists::{self, Found};
use raff_db::{Db, Error};
use serde::Deserialize;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::need;

async fn all(db: &Db, me: &LoggedIn, ids: Result<Vec<Uuid>, Error>) -> ApiResult<Json<Vec<Found>>> {
    Ok(Json(lists::some(db, me.session.person, &ids?).await?))
}

/// What others shared with me, the newest first. Whole shared drives are in the list of drives.
#[get("/api/shared")]
async fn shared_with_me(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<Found>>> {
    all(&db, &me, lists::shared_with(&db, me.session.person).await).await
}

/// What I starred, the last one first.
#[get("/api/starred")]
async fn starred(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<Found>>> {
    all(&db, &me, lists::starred(&db, me.session.person).await).await
}

/// The files I opened last, at most 100.
#[get("/api/recent")]
async fn recent(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<Found>>> {
    all(&db, &me, lists::opened(&db, me.session.person).await).await
}

/// Everything I made a public link for, the newest first.
#[get("/api/links")]
async fn linked(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<Found>>> {
    all(&db, &me, lists::linked(&db, me.session.person).await).await
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Words {
    /// Any parts of the name, in any order.
    text: String,
}

/// Finds files and folders by their name, in everything that I can open, at most 100.
#[get("/api/search")]
async fn search(
    State(db): State<Db>,
    me: LoggedIn,
    Query(Words { text }): Query<Words>,
) -> ApiResult<Json<Vec<Found>>> {
    // No name can have this letter, and Postgres refuses it.
    let text = raff_core::name::normal(&text).replace('\0', " ");
    all(&db, &me, lists::search(&db, me.session.person, text.trim()).await).await
}

#[put("/api/items/{id}/star")]
async fn star(State(db): State<Db>, me: LoggedIn, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    set_star(&db, &me, id, true).await
}

#[delete("/api/items/{id}/star")]
async fn unstar(State(db): State<Db>, me: LoggedIn, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    set_star(&db, &me, id, false).await
}

async fn set_star(db: &Db, me: &LoggedIn, id: Uuid, is_on: bool) -> ApiResult<StatusCode> {
    need(db, me, id, Level::View).await?;
    lists::star(db, me.session.person, id, is_on).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The app tells that I looked at this file, for the list of what I opened last.
#[put("/api/items/{id}/opened")]
async fn opened(State(db): State<Db>, me: LoggedIn, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    need(&db, &me, id, Level::View).await?;
    lists::open(&db, me.session.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
