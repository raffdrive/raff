//! Saved searches: they open like a folder, and show what fits right then.

use axkit::prelude::*;
use raff_db::Db;
use raff_db::saved_searches::{self, SavedSearch};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::filters::Filters;

/// More would not fit into any list to choose from.
const MOST: i64 = 100;
const LONGEST: usize = 50;

/// All my saved searches, by name.
#[get("/api/searches")]
async fn my_searches(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<SavedSearch>>> {
    Ok(Json(saved_searches::list(&db, me.session.person).await?))
}

#[derive(Deserialize, ToSchema)]
struct NewSearch {
    name: String,
    /// What is behind the `?` of a search, such as `text=boat&type=pdf`.
    filters: String,
}

#[derive(Serialize, ToSchema)]
struct SearchSaved {
    id: Uuid,
}

fn checked(name: &str) -> ApiResult<&str> {
    let name = name.trim();
    let is_good = (1..=LONGEST).contains(&name.chars().count()) && !name.contains(char::is_control);
    let text = || {
        ApiError::bad_request(format!("A saved search has a name of 1 to {LONGEST} characters."))
    };
    is_good.then_some(name).ok_or_else(text)
}

async fn known(db: &Db, me: &LoggedIn, filters: &str) -> ApiResult<()> {
    let address = format!("/?{filters}").parse().ok().filter(|_| filters.len() <= 2000);
    let known = address.and_then(|address| Query::<Filters>::try_from_uri(&address).ok());
    let Some(Query(known)) = known else {
        return Err(ApiError::bad_request("This filter does not exist."));
    };
    known.wanted(db, me).await.map(drop)
}

/// Keeps a search with its filters. "The last 7 days" still means that a month later.
#[post("/api/searches")]
async fn save_search(
    State(db): State<Db>,
    me: LoggedIn,
    Json(new): Json<NewSearch>,
) -> ApiResult<Json<SearchSaved>> {
    let name = checked(&new.name)?;
    known(&db, &me, &new.filters).await?;
    let id = saved_searches::add(&db, me.session.person, name, &new.filters, MOST).await?;
    let too_many = || ApiError::conflict(format!("You can have {MOST} saved searches."));
    Ok(Json(SearchSaved { id: id.ok_or_else(too_many)? }))
}

#[derive(Deserialize, ToSchema)]
struct ChangedSearch {
    name: Option<String>,
    filters: Option<String>,
}

/// Gives it another name or other filters. What is left out stays as it is.
#[patch("/api/searches/{id}")]
async fn change_search(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(new): Json<ChangedSearch>,
) -> ApiResult<StatusCode> {
    let name = new.name.as_deref().map(checked).transpose()?;
    if let Some(filters) = &new.filters {
        known(&db, &me, filters).await?;
    }
    let filters = new.filters.as_deref();
    let is_there = saved_searches::change(&db, me.session.person, id, name, filters).await?;
    let gone = || ApiError::not_found("You have no such search any more.");
    is_there.then_some(StatusCode::NO_CONTENT).ok_or_else(gone)
}

/// Forgets the search. The files stay as they are.
#[delete("/api/searches/{id}")]
async fn remove_search(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    saved_searches::remove(&db, me.session.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
