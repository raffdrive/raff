//! Finds files and folders by their name, and files by what is written in them.

use std::collections::{HashMap, HashSet};

use axkit::prelude::*;
use raff_core::search::{Place, Search, Wanted as Words};
use raff_db::lists::{self, Found};
use raff_db::search::{self, COPIES, Match, Matches, Wanted};
use raff_db::{Db, files, looking};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::filters::Filters;
use crate::lists::all;
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::similar;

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
    if filters.like.is_some() || wanted.text.is_empty() && !filters.is_narrow() {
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
pub(crate) struct FoundInside {
    #[serde(flatten)]
    pub found: Found,
    /// The first page with the words, if it has more than one.
    pub page: Option<u32>,
    /// What is written around the words. Every second piece is one of them.
    pub text: Vec<String>,
}

#[derive(Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Inside {
    pub files: Vec<FoundInside>,
    /// These are only the best ones. Others have the words too.
    pub has_more: bool,
    /// So many files in the same drives are not read yet, and can be missing here.
    pub unread: i64,
}

impl Inside {
    /// Shows each of these files with the place that belongs to it.
    pub async fn show(
        &mut self,
        db: &Db,
        me: Uuid,
        ids: &[Uuid],
        places: Vec<Place>,
    ) -> ApiResult<()> {
        let mut places: HashMap<_, _> = ids.iter().zip(places).collect();
        let files = lists::some(db, me, ids).await?.into_iter();
        self.files = files
            .map(|found| {
                let Place { page, text } = places.remove(&found.item.id).unwrap_or_default();
                FoundInside { found, page, text }
            })
            .collect();
        Ok(())
    }
}

/// Without those that nobody may open because of the virus scanner.
pub(crate) async fn may_open<T>(
    db: &Db,
    scanning: &Scanning,
    person: Uuid,
    mut files: Vec<(Match, T)>,
) -> ApiResult<(Vec<Uuid>, Vec<T>)> {
    let ids: Vec<_> = files.iter().map(|(it, _)| it.id).collect();
    let mut stored = files::contents(db, person, &ids).await?;
    stored.retain(|_, stored| scanning.may_open(stored).is_ok());
    files.retain(|(it, _)| stored.contains_key(&it.id));
    Ok(files.into_iter().map(|(it, more)| (it.id, more)).unzip())
}

/// Files with all these words in their text that pass the filters, the best ones first, at most 50.
/// The last letters of a word may be missing, and words in quotes stand side by side.
/// Files with exactly what was typed go first.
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
    let mut inside = Inside::default();
    let Some(search) = looking.search().filter(|_| filters.like.is_none()) else {
        return Ok(Json(inside));
    };
    let person = me.session.person;
    inside.unread = looking::unread(&db, &search::drives_with(&db, person).await?).await?;

    let is_narrow = wanted.folder.is_some() || filters.is_narrow();
    let (mine, is_all) = with_words(&db, search, person, &wanted, is_narrow, &text, MOST).await?;
    let (ids, keys) = may_open(&db, &scanning, person, mine).await?;
    let places = search.show(&text, &keys).await?;
    inside.show(&db, person, &ids, places).await?;
    inside.has_more = !is_all;
    Ok(Json(inside))
}

/// Where a search has to look: in all files of some drives, or only at some files.
#[derive(Debug)]
pub(crate) struct Here {
    pub drives: Vec<String>,
    pub only: Option<Vec<String>>,
}

impl Here {
    pub async fn of(db: &Db, person: Uuid, wanted: &Wanted, is_narrow: bool) -> ApiResult<Self> {
        // A few files in a big drive: the search looks only at these, so none of them can be missed.
        if is_narrow {
            let few = search::find(db, person, wanted, MOST_LOOKED_AT).await?;
            if few.is_all {
                let ids: Vec<_> = few.items.iter().map(|it| it.id).collect();
                return Ok(Self { drives: vec![], only: Some(search::keys(db, &ids).await?) });
            }
        }
        let drives = search::drives_with(db, person).await?;
        Ok(Self { drives: drives.iter().map(Uuid::to_string).collect(), only: None })
    }
}

/// Those files with these keys that pass the filters and that this person may open, in this order.
/// Is that all of them?
pub(crate) async fn mine(
    db: &Db,
    person: Uuid,
    wanted: &Wanted,
    keys: &[String],
) -> ApiResult<(Vec<(Match, String)>, bool)> {
    let files = search::with_contents(db, keys).await?;
    let is_all = !files.chunk_by(|(_, one), (_, next)| one == next).any(|it| it.len() == COPIES);
    let ids = files.iter().map(|(id, _)| *id).collect();
    let mut keys: HashMap<_, _> = files.into_iter().collect();
    let fit = search::among(db, person, wanted, ids).await?.into_iter();
    Ok((fit.filter_map(|it| keys.remove(&it.id).map(|key| (it, key))).collect(), is_all))
}

/// The files with these words in their text, each with its key in the search. Is that all of them?
async fn with_words(
    db: &Db,
    search: &Search,
    person: Uuid,
    wanted: &Wanted,
    is_narrow: bool,
    text: &str,
    most: usize,
) -> ApiResult<(Vec<(Match, String)>, bool)> {
    // One letter is in every file, but in Chinese it is a whole word.
    if text.chars().count() < 2 && text.is_ascii() {
        return Ok((vec![], true));
    }
    let here = Here::of(db, person, wanted, is_narrow).await?;
    let (mut all, mut is_all) = (Vec::new(), true);
    for typos in [false, true] {
        let (mut skip, mut some) = (0, most.max(100));
        while all.len() < most && some > 0 {
            let words = Words {
                words: text,
                drives: &here.drives,
                only: here.only.as_deref(),
                skip,
                most: some,
                typos,
            };
            let found = search.find(&words).await?;
            let (mine, has_all) = mine(db, person, wanted, &found).await?;
            all.extend(mine);
            is_all &= has_all;
            if found.len() < some {
                break;
            }
            is_all &= skip + some < MOST_LOOKED_AT && all.len() < most;
            // Everything so far belongs to others: this person has a small folder in a big drive.
            skip += some;
            some = (some * 4).min(MOST_LOOKED_AT.saturating_sub(skip));
        }
        if !all.is_empty() {
            break;
        }
    }
    is_all &= all.len() <= most;
    all.truncate(most);
    Ok((all, is_all))
}

/// What has these words in its name or in its text and passes the filters, each once. At most so
/// many of both. Without any of that, everything.
pub(crate) async fn fitting(
    db: &Db,
    looking: &Looking,
    me: &LoggedIn,
    filters: &Filters,
    most: usize,
) -> ApiResult<Matches> {
    let person = me.session.person;
    if filters.like.is_some() {
        return similar::fitting(db, looking, me, filters).await;
    }
    let mut wanted = filters.wanted(db, me).await?;
    let mut all = search::find(db, person, &wanted, most).await?;
    let text = std::mem::take(&mut wanted.text);
    let Some(search) = looking.search().filter(|_| !text.is_empty()) else { return Ok(all) };
    let is_narrow = wanted.folder.is_some() || filters.is_narrow();
    let (inside, is_all) = with_words(db, search, person, &wanted, is_narrow, &text, most).await?;
    all.is_all &= is_all;
    let named: HashSet<_> = all.items.iter().map(|it| it.id).collect();
    all.items.extend(inside.into_iter().map(|(it, _)| it).filter(|it| !named.contains(&it.id)));
    Ok(all)
}
