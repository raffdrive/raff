//! Finds files and folders by their name, and files by what is written in them.

use std::collections::{HashMap, HashSet};

use axkit::prelude::*;
use raff_core::search::{Place, Search, Wanted as Words};
use raff_db::lists::{self, Found};
use raff_db::search::{self, Match, Matches, Wanted};
use raff_db::{Db, files, looking};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::filters::Filters;
use crate::lists::all;
use crate::looking::Looking;
use crate::scanning::Scanning;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Page {
    /// So many were here before.
    #[serde(default)]
    skip: usize,
}

/// So many files and folders in one answer.
const PAGE: usize = 100;

/// Files and folders with all these parts of words in their name that pass the filters, in everything
/// that I can open: 100 of them, the newest first. Without a word and without a filter, nothing.
#[get("/api/search")]
async fn search(
    State(db): State<Db>,
    me: LoggedIn,
    Query(filters): Query<Filters>,
    Query(page): Query<Page>,
) -> ApiResult<Json<Vec<Found>>> {
    let wanted = filters.wanted(&db, &me).await?;
    if wanted.text.is_empty() && !filters.is_narrow() {
        return Ok(Json(vec![]));
    }
    let person = me.session.person;
    let found = search::find(&db, person, &wanted, page.skip.saturating_add(PAGE)).await?;
    let ids = found.items.iter().skip(page.skip).map(|it| it.id).collect();
    all(&db, &me, Ok(ids)).await
}

/// So many files at most.
const MOST: usize = 50;
/// Among the best so many of all files in the same drives, we look for those that I may open.
const MOST_LOOKED_AT: usize = 10_000;

#[derive(Serialize, ToSchema)]
struct FoundInside {
    #[serde(flatten)]
    found: Found,
    /// The first page with the words, if it has more than one.
    page: Option<u32>,
    /// What is written around the words. Every second piece is one of them.
    text: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct Inside {
    files: Vec<FoundInside>,
    /// So many files in the same drives are not read yet, and can be missing here.
    unread: i64,
}

/// Files with all these words in their text that pass the filters, the best ones first, at most 50.
/// The last letters of a word may be missing, and words in quotes stand side by side.
#[get("/api/search/inside")]
async fn search_inside(
    State(db): State<Db>,
    State(looking): State<Looking>,
    State(scanning): State<Scanning>,
    me: LoggedIn,
    Query(filters): Query<Filters>,
) -> ApiResult<Json<Inside>> {
    let mut wanted = filters.wanted(&db, &me).await?;
    let text = std::mem::take(&mut wanted.text);
    let mut inside = Inside { files: vec![], unread: 0 };
    let Some(search) = looking.search() else { return Ok(Json(inside)) };
    let person = me.session.person;
    inside.unread = looking::unread(&db, &search::drives_with(&db, person).await?).await?;

    let is_narrow = wanted.folder.is_some() || filters.is_narrow();
    let mine = with_words(&db, search, person, &wanted, is_narrow, &text, MOST).await?;
    let mut mine: Vec<_> = mine.into_iter().map(|(it, key)| (it.id, key)).collect();
    let ids: Vec<_> = mine.iter().map(|(id, _)| *id).collect();
    let mut stored = files::contents(&db, person, &ids).await?;
    stored.retain(|_, stored| scanning.may_open(stored).is_ok());
    mine.retain(|(id, _)| stored.contains_key(id));

    let (ids, keys): (Vec<_>, Vec<_>) = mine.into_iter().unzip();
    let mut places: HashMap<_, _> = ids.iter().zip(search.show(&text, &keys).await?).collect();
    let files = lists::some(&db, person, &ids).await?.into_iter();
    inside.files = files
        .map(|found| {
            let Place { page, text } = places.remove(&found.item.id).unwrap_or_default();
            FoundInside { found, page, text }
        })
        .collect();
    Ok(Json(inside))
}

/// The files with these words in their text, each with its key in the search.
async fn with_words(
    db: &Db,
    search: &Search,
    person: Uuid,
    wanted: &Wanted,
    is_narrow: bool,
    text: &str,
    most: usize,
) -> ApiResult<Vec<(Match, String)>> {
    // One letter is in every file, but in Chinese it is a whole word.
    if text.chars().count() < 2 && text.is_ascii() {
        return Ok(vec![]);
    }
    // A few files in a big drive: the search looks only at these, so none of them can be missed.
    let mut only = None;
    if is_narrow {
        let few = search::find(db, person, wanted, MOST_LOOKED_AT).await?;
        if few.is_all {
            let ids: Vec<_> = few.items.iter().map(|it| it.id).collect();
            only = Some(search::keys(db, &ids).await?);
        }
    }
    let drives: Vec<_> = match only {
        Some(_) => vec![],
        None => search::drives_with(db, person).await?.iter().map(Uuid::to_string).collect(),
    };
    let mut mine = Vec::new();
    for typos in [false, true] {
        let (mut skip, mut some) = (0, most.max(100));
        while mine.len() < most && some > 0 {
            let words = Words {
                words: text,
                drives: &drives,
                only: only.as_deref(),
                skip,
                most: some,
                typos,
            };
            let found = search.find(&words).await?;
            let files = search::with_contents(db, &found).await?;
            let ids = files.iter().map(|(id, _)| *id).collect();
            let mut keys: HashMap<_, _> = files.into_iter().collect();
            let fit = search::among(db, person, wanted, ids).await?.into_iter();
            mine.extend(fit.filter_map(|it| keys.remove(&it.id).map(|key| (it, key))));
            if found.len() < some {
                break;
            }
            // Everything so far belongs to others: this person has a small folder in a big drive.
            skip += some;
            some = (some * 4).min(MOST_LOOKED_AT.saturating_sub(skip));
        }
        if !mine.is_empty() {
            break;
        }
    }
    mine.truncate(most);
    Ok(mine)
}

/// What has these words in its name or in its text and passes the filters, each once. At most so
/// many of both.
pub(crate) async fn fitting(
    db: &Db,
    looking: &Looking,
    me: &LoggedIn,
    filters: &Filters,
    most: usize,
) -> ApiResult<Matches> {
    let person = me.session.person;
    let mut wanted = filters.wanted(db, me).await?;
    if wanted.text.is_empty() && !filters.is_narrow() {
        return Ok(Matches { is_all: true, ..Matches::default() });
    }
    let mut all = search::find(db, person, &wanted, most).await?;
    let text = std::mem::take(&mut wanted.text);
    let Some(search) = looking.search().filter(|_| !text.is_empty()) else { return Ok(all) };
    let is_narrow = wanted.folder.is_some() || filters.is_narrow();
    let inside = with_words(db, search, person, &wanted, is_narrow, &text, most).await?;
    all.is_all &= inside.len() < most;
    let named: HashSet<_> = all.items.iter().map(|it| it.id).collect();
    all.items.extend(inside.into_iter().map(|(it, _)| it).filter(|it| !named.contains(&it.id)));
    Ok(all)
}
