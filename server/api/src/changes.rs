//! What changed since the last time, for open websites and phones.

use std::collections::BTreeSet;

use axkit::prelude::*;
use raff_db::changes::{self, ChangedItem, Place};
use raff_db::lists::{self, Found};
use raff_db::{Db, news};
use serde::{Deserialize, Serialize};

use crate::device::LoggedIn;

const MOST: i64 = 1000;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Since {
    /// What came as `next` the last time. Without it: only where to begin.
    after: Option<String>,
}

#[derive(Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Changes {
    /// The oldest first. The same file can be in it more than once.
    changes: Vec<ChangedItem>,
    /// How all of them are now, except those that are gone or that I may not open any more.
    items: Vec<Found>,
    /// Ask with this the next time.
    next: String,
    /// There are more right now.
    has_more: bool,
    /// This device has to load everything again, and forget what it knows. It was away for too long,
    /// something closed for this person, or the server was restored from a backup.
    start_again: bool,
    /// So many news I have not seen yet, up to a hundred.
    unseen: i64,
}

/// What changed since the last time in everything that I can open.
#[get("/api/changes")]
async fn what_changed(
    State(db): State<Db>,
    me: LoggedIn,
    Query(since): Query<Since>,
) -> ApiResult<Json<Changes>> {
    let end = changes::end(&db).await?;
    let unseen = news::unseen(&db, me.session.person, me.session.id).await?;
    let nothing = |start_again| {
        let next = end.to_string();
        Ok(Json(Changes { next, start_again, unseen, ..Changes::default() }))
    };
    let Some(after) = since.after else { return nothing(false) };
    let after: Option<Place> = after.parse().ok();
    let Some(after) = after.filter(|after| after.is_known(&end)) else { return nothing(true) };

    let person = me.session.person;
    if changes::is_other_access(&db, person, &after, &end).await? {
        return nothing(true);
    }

    let mut changes = changes::list(&db, person, &after, &end, MOST).await?;
    if changes.iter().any(|change| change.is_above) {
        return nothing(true); // everything in a folder that they cannot see came or went with it
    }
    let last = changes.last().filter(|_| changes.len() as i64 == MOST);
    let last = last.and_then(|last| Some(Place { tx: last.tx.parse().ok()?, id: last.id, ..end }));
    let has_more = last.is_some();
    let next = last.unwrap_or(end).to_string();
    changes.retain(|change| change.is_visible);
    let ids: BTreeSet<_> = changes.iter().map(|change| change.item).collect();
    let items = lists::some(&db, person, &Vec::from_iter(ids)).await?;
    Ok(Json(Changes { changes, items, next, has_more, start_again: false, unseen }))
}
