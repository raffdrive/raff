//! Finds files and folders by their name, and files by what is written in them.

use std::collections::HashMap;

use axkit::prelude::*;
use raff_core::search::Wanted;
use raff_db::lists::{self, Found};
use raff_db::{Db, files, looking};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::lists::all;
use crate::looking::Looking;
use crate::scanning::Scanning;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Words {
    /// Any words, in any order.
    text: String,
}

impl Words {
    fn text(&self) -> String {
        // A longer one would make everybody else wait.
        let text: String = self.text.chars().take(200).collect();
        // No name can have this letter, and Postgres refuses it.
        raff_core::name::normal(&text).replace('\0', " ").trim().to_owned()
    }
}

/// Files and folders with all these parts of words in their name, in everything that I can open, at
/// most 100.
#[get("/api/search")]
async fn search(
    State(db): State<Db>,
    me: LoggedIn,
    Query(words): Query<Words>,
) -> ApiResult<Json<Vec<Found>>> {
    all(&db, &me, lists::search(&db, me.session.person, &words.text()).await).await
}

/// So many files at most.
const MOST: usize = 50;
/// Among the best so many of all files in the same drives, we look for those that I may open.
const MOST_LOOKED_AT: usize = 10_000;

#[derive(Serialize, ToSchema)]
struct FoundInside {
    #[serde(flatten)]
    found: Found,
    /// What is written around the words. Every second piece is one of them.
    text: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct Inside {
    files: Vec<FoundInside>,
    /// So many files in the same drives are not read yet, and can be missing here.
    unread: i64,
}

/// Files with all these words in their text, the best ones first, at most 50. The last letters of a
/// word may be missing, and words in quotes stand side by side.
#[get("/api/search/inside")]
async fn search_inside(
    State(db): State<Db>,
    State(looking): State<Looking>,
    State(scanning): State<Scanning>,
    me: LoggedIn,
    Query(words): Query<Words>,
) -> ApiResult<Json<Inside>> {
    let (person, text) = (me.session.person, words.text());
    let mut inside = Inside { files: vec![], unread: 0 };
    let Some(search) = looking.search() else { return Ok(Json(inside)) };
    // One letter is in every file, but in Chinese it is a whole word.
    if text.chars().count() < 2 && text.is_ascii() {
        return Ok(Json(inside));
    }
    let drives = lists::drives_with(&db, person).await?;
    inside.unread = looking::unread(&db, &drives).await?;
    let drives: Vec<_> = drives.iter().map(Uuid::to_string).collect();

    let mut mine = Vec::new();
    for typos in [false, true] {
        let (mut skip, mut most) = (0, 100);
        while mine.len() < MOST && most > 0 {
            let wanted = Wanted { words: &text, drives: &drives, skip, most, typos };
            let found = search.find(&wanted).await?;
            mine.extend(lists::with_contents(&db, person, &found, MOST - mine.len()).await?);
            if found.len() < most {
                break;
            }
            // Everything so far belongs to others: this person has a small folder in a big drive.
            skip += most;
            most = (most * 4).min(MOST_LOOKED_AT.saturating_sub(skip));
        }
        if !mine.is_empty() {
            break;
        }
    }
    let ids: Vec<_> = mine.iter().map(|(id, _)| *id).collect();
    let mut stored = files::contents(&db, person, &ids).await?;
    stored.retain(|_, stored| scanning.may_open(stored).is_ok());
    mine.retain(|(id, _)| stored.contains_key(id));

    let (ids, keys): (Vec<_>, Vec<_>) = mine.into_iter().unzip();
    let mut texts: HashMap<_, _> = ids.iter().zip(search.show(&text, &keys).await?).collect();
    let files = lists::some(&db, person, &ids).await?.into_iter();
    inside.files = files
        .map(|found| FoundInside { text: texts.remove(&found.item.id).unwrap_or_default(), found })
        .collect();
    Ok(Json(inside))
}
