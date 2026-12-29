//! Finds files that are about something, also if they say it with other words or in another language.

use std::collections::HashMap;

use axkit::prelude::*;
use raff_core::meanings::{About, Near, Wanted};
use raff_db::access::Level;
use raff_db::search::{self, Match, Matches};
use raff_db::{Db, learning, looking};

use crate::device::LoggedIn;
use crate::files::need;
use crate::filters::Filters;
use crate::learning::meanings;
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::search::{Here, Inside, may_open, mine};

/// So many files at most.
const MOST: usize = 20;
/// Among the nearest so many of all files in the same drives, we look for those that I may open.
const MOST_LOOKED_AT: usize = 10_000;
/// How near a file has to be. In our test with 1,000 texts and 126 questions in six languages, four
/// of five right ones are nearer than this, and beside them stands less than one wrong one.
const NEAR: f32 = 0.31;
/// Two files have more to say than a question, and so more in common.
const NEAR_FILE: f32 = 0.36;
/// What is so much further away from a question than the nearest one is about something else.
const BEHIND: f32 = 0.1;

/// Files that are about these words, or the same as the file in `like`, and that pass the filters:
/// the nearest ones first, at most 20. Some can also have the words themselves. The text is what is
/// written in the nearest place.
#[get("/api/search/similar")]
async fn search_similar(
    State(db): State<Db>,
    State(looking): State<Looking>,
    State(scanning): State<Scanning>,
    me: LoggedIn,
    Query(filters): Query<Filters>,
) -> ApiResult<Json<Inside>> {
    let mut similar = Inside::default();
    let near = nearest(&db, &looking, &me, &filters).await?;
    let Some(search) = looking.search() else { return Ok(Json(similar)) };
    if meanings(&looking, &db).await?.is_none() {
        return Ok(Json(similar));
    }
    let person = me.session.person;
    let drives = search::drives_with(&db, person).await?;
    similar.unread = looking::unread(&db, &drives).await? + learning::left_in(&db, &drives).await?;
    let (ids, near) = may_open(&db, &scanning, person, near).await?;
    let places: Vec<_> = near.into_iter().map(|near| (near.key, near.at)).collect();
    let places = search.begin(&places).await?;
    similar.show(&db, person, &ids, places).await?;
    Ok(Json(similar))
}

/// The same, for counting them.
pub(crate) async fn fitting(
    db: &Db,
    looking: &Looking,
    me: &LoggedIn,
    filters: &Filters,
) -> ApiResult<Matches> {
    let near = nearest(db, looking, me, filters).await?;
    Ok(Matches { items: near.into_iter().map(|(it, _)| it).collect(), is_all: true })
}

async fn nearest(
    db: &Db,
    looking: &Looking,
    me: &LoggedIn,
    filters: &Filters,
) -> ApiResult<Vec<(Match, Near)>> {
    let person = me.session.person;
    let mut wanted = filters.wanted(db, me).await?;
    let Some(meanings) = meanings(looking, db).await? else {
        let off = || ApiError::conflict("Search by meaning is turned off.");
        return if filters.like.is_some() { Err(off()) } else { Ok(vec![]) };
    };
    let (about, least) = if let Some(file) = filters.like {
        need(db, me, file, Level::View).await?;
        let Some(key) = search::keys(db, &[file]).await?.pop() else { return Ok(vec![]) };
        (About::File(key), NEAR_FILE)
    } else {
        // Whoever writes quotes means exactly these words.
        let text = std::mem::take(&mut wanted.text);
        if text.contains(['"', '“', '”', '„', '«', '»']) || !says_something(&text) {
            return Ok(vec![]);
        }
        (About::Text(text), NEAR)
    };
    let is_narrow = wanted.folder.is_some() || filters.is_narrow();
    let here = Here::of(db, person, &wanted, is_narrow).await?;
    let mut all = Vec::new();
    // Mostly the first ones are enough. This person can also have a small folder in a big drive.
    for most in [200, MOST_LOOKED_AT] {
        let (drives, only) = (&here.drives[..], here.only.as_deref());
        let near = meanings.find(&Wanted { about: &about, drives, only, most, least }).await?;
        let is_all = near.len() < most;
        let keys: Vec<_> = near.iter().map(|near| near.key.clone()).collect();
        let near: HashMap<_, _> = near.into_iter().map(|near| (near.key.clone(), near)).collect();
        let (mine, _) = mine(db, person, &wanted, &keys).await?;
        all = mine
            .into_iter()
            .filter(|(it, _)| Some(it.id) != filters.like)
            .filter_map(|(it, key)| Some((it, near.get(&key)?.clone())))
            .collect();
        if is_all || all.len() >= MOST {
            break;
        }
    }
    // Beside a copy of a file, everything else would be far away.
    if filters.like.is_none() {
        let nearest = all.first().map_or(0.0, |(_, near)| near.near);
        all.retain(|(_, near)| near.near >= nearest - BEHIND);
    }
    all.truncate(MOST);
    Ok(all)
}

/// Numbers and the first letters of a word are about nothing.
fn says_something(text: &str) -> bool {
    text.chars().filter(|it| it.is_alphabetic()).count() > 2
        || text.chars().any(|it| ('\u{3400}'..='\u{9fff}').contains(&it))
}
