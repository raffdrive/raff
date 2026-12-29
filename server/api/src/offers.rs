//! Words that somebody types and that could be a filter: "invoice pdf last week". They are only
//! offered. Until somebody takes one, all of it is a word like any other.

use std::ops::Range;

use axkit::prelude::*;
use raff_core::name::plain;
use raff_db::search::{self, Wanted};
use raff_db::{Db, tags};
use serde::Serialize;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::filters::{Days, Filter, Filters};
use crate::labels::{self, TIMES};
use crate::languages::Language;
use crate::looking::Looking;
use crate::search::fitting;

#[derive(Debug, Serialize, ToSchema)]
struct Offered {
    filter: Filter,
    value: String,
    label: String,
}

/// Often one filter. If several words could be one, the first offer is all of them together.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Offer {
    filters: Vec<Offered>,
    /// What is left of the text when somebody takes it.
    text: String,
    /// So much is found then.
    count: usize,
    is_more: bool,
}

/// So many at once, in the order of the words.
const MOST: usize = 4;
/// Nobody counts further.
const COUNTED: usize = 1000;
/// More words are a sentence and no filters.
const LONGEST: usize = 12;
/// A shorter beginning of a word can be anything.
const SHORT: usize = 3;

/// Which of these words could be a filter, and how much it would find. One that finds nothing is not
/// offered.
#[get("/api/search/offers")]
async fn search_offers(
    State(db): State<Db>,
    State(looking): State<Looking>,
    me: LoggedIn,
    Query(filters): Query<Filters>,
) -> ApiResult<Json<Vec<Offer>>> {
    let text = filters.text();
    let words: Vec<_> = text.split_whitespace().collect();
    if words.is_empty() || words.len() > LONGEST || text.contains('"') {
        return Ok(Json(vec![]));
    }
    let (today, _) = search::today(&db, filters.zone.as_deref().unwrap_or_default()).await?;
    let book = Book::of(Language::asked(), today);
    let mut found = book.read(&words);
    found.extend(names(&db, me.session.person, &words).await?);
    found.sort_by_key(|(at, ..)| at.start);

    let active = filters.active();
    found.retain(|(_, filter, value)| !active.contains(&(*filter, value.clone())));

    let mut together: Vec<&Meaning> = Vec::new();
    for one in &found {
        let is_free = |it: &&Meaning| it.0.end <= one.0.start && it.1 != one.1;
        if together.iter().all(is_free) {
            together.push(one);
        }
    }
    let alone = found.iter().map(|one| vec![one]);
    let all = (together.len() > 1).then_some(together).into_iter().chain(alone);
    let mut offers = Vec::new();
    for meanings in all {
        if offers.len() == MOST {
            break;
        }
        let used = |n: usize| {
            meanings
                .iter()
                .any(|(at, ..)| (book.with_small_words(&words, at.start)..at.end).contains(&n))
        };
        let left = words.iter().enumerate().filter(|(n, _)| !used(*n)).map(|(_, word)| *word);
        let text = left.collect::<Vec<_>>().join(" ");
        let mut new = Filters { text: text.clone(), ..filters.clone() };
        for (_, filter, value) in &meanings {
            new = new.with(*filter, Some(value));
        }
        let matches = fitting(&db, &looking, &me, &new, COUNTED).await?;
        let count = matches.items.len().min(COUNTED);
        if count == 0 {
            continue;
        }
        let mut filters = Vec::new();
        for (_, filter, value) in meanings {
            let name = labels::name(&db, me.session.person, *filter, value).await?;
            let label = labels::alone(*filter, value, name);
            filters.push(Offered { filter: *filter, value: value.clone(), label });
        }
        offers.push(Offer { filters, text, count, is_more: !matches.is_all });
    }
    Ok(Json(offers))
}

/// Which words, and what they could mean.
type Meaning = (Range<usize>, Filter, String);

/// What people say for each filter, in their language and in English.
struct Book {
    today: Date,
    /// All as [`plain`] text.
    said: Vec<(String, Filter, String)>,
    months: Vec<(String, usize)>,
    opened: Vec<String>,
    small: Vec<String>,
}

const SAID: [(&str, Filter, &str); 11] = [
    ("folder, folders, directory", Filter::Type, "folder"),
    ("PDF, PDFs", Filter::Type, "pdf"),
    (
        "document, documents, letter, letters, Word, slides, presentation, PowerPoint",
        Filter::Type,
        "doc",
    ),
    ("table, tables, sheet, sheets, spreadsheet, spreadsheets, Excel", Filter::Type, "sheet"),
    ("picture, pictures, photo, photos, image, images", Filter::Type, "picture"),
    ("video, videos, film, films, movie, movies", Filter::Type, "video"),
    ("music, song, songs, sound, audio, recording, recordings", Filter::Type, "sound"),
    ("ZIP, archive, archives", Filter::Type, "zip"),
    ("starred, favorite, favorites", Filter::Starred, "true"),
    ("never opened, not opened, unopened, unread", Filter::Opened, "never"),
    ("big, large, huge", Filter::Size, "100000000-"),
];

impl Book {
    fn of(language: Language, today: Date) -> Self {
        let both = if language == Language::ENGLISH {
            vec![language]
        } else {
            vec![language, Language::ENGLISH]
        };
        let list = |english: &str| -> Vec<String> {
            both.iter()
                .flat_map(|language| {
                    language.say(english, &[]).split(", ").map(plain).collect::<Vec<_>>()
                })
                .collect()
        };
        let all = SAID.iter();
        let mut said: Vec<_> = all
            .flat_map(|(words, filter, value)| {
                list(words).into_iter().map(|word| (word, *filter, (*value).to_owned()))
            })
            .collect();
        for (value, name) in TIMES {
            said.extend(list(name).into_iter().map(|word| (word, Filter::Date, value.to_owned())));
        }
        let months = both.iter().flat_map(|language| {
            labels::months(*language).into_iter().enumerate().map(|(n, name)| (plain(&name), n + 1))
        });
        Self {
            today,
            said,
            months: months.collect(),
            opened: list("opened, viewed, seen"),
            small: list("from, by, in, of, on, the"),
        }
    }

    fn read(&self, words: &[&str]) -> Vec<Meaning> {
        let words: Vec<_> = words.iter().map(|word| plain(word)).collect();
        let mut found = Vec::new();
        let mut at = 0;
        while at < words.len() {
            // The longest one says the most: "last week" and not only "last".
            let longest = (1..=4).rev().find_map(|length| {
                let some = words.get(at..at + length)?;
                // Somebody may still be typing the last one.
                let is_end = at + length == words.len();
                let (filter, value) = self.meaning(some, is_end)?;
                Some((at..at + length, filter, value))
            });
            at = longest.as_ref().map_or(at + 1, |(range, ..)| range.end);
            found.extend(longest);
        }
        found
    }

    fn meaning(&self, words: &[String], is_end: bool) -> Option<(Filter, String)> {
        let text = words.join(" ");
        let is_long = text.chars().count() >= SHORT;
        let is = |said: &str| *said == text || is_end && is_long && said.starts_with(&text);
        if let Some((_, filter, value)) = self.said.iter().find(|(said, ..)| is(said)) {
            return Some((*filter, value.clone()));
        }
        if let [first, rest @ ..] = words
            && !rest.is_empty()
            && self.opened.contains(first)
        {
            let (filter, value) = self.meaning(rest, is_end)?;
            return (filter == Filter::Date).then_some((Filter::Opened, value));
        }
        if let [end] = words
            && let Some(name) = end.strip_prefix("*.").or(end.strip_prefix('.'))
            && (1..20).contains(&name.len())
            && name.chars().all(char::is_alphanumeric)
        {
            return Some((Filter::Type, format!(".{name}")));
        }
        self.day(words).map(|day| (Filter::Date, day))
    }

    /// "2025", "March", "March 2025", "14 March 2025", "14.3.2025" and "2025-03-14".
    fn day(&self, words: &[String]) -> Option<String> {
        let is_year = |word: &&String| {
            word.len() == 4 && word.parse().is_ok_and(|year: i32| (1970..=2100).contains(&year))
        };
        let month = |word: &String| Some(self.months.iter().find(|(name, _)| name == word)?.1);
        let day = |word: &String| word.trim_end_matches('.').parse::<u8>().ok();
        let written = match words {
            [year] if is_year(&year) => year.clone(),
            [one] if one.contains(['.', '-']) => {
                if Days::of(one, self.today).is_some() {
                    return Some(one.clone());
                }
                let [day, month, year] = one.split('.').collect::<Vec<_>>().try_into().ok()?;
                format!("{year}-{month:0>2}-{day:0>2}")
            }
            // Without a year it is the last one that there was.
            [name] => {
                let (month, now) = (month(name)?, usize::from(u8::from(self.today.month())));
                let year = self.today.year() - i32::from(month > now);
                format!("{year}-{month:02}")
            }
            [name, year] if is_year(&year) => format!("{year}-{:02}", month(name)?),
            [number, name, year] if is_year(&year) => {
                format!("{year}-{:02}-{:02}", month(name)?, day(number)?)
            }
            _ => return None,
        };
        Days::of(&written, self.today).map(|_| written)
    }

    /// "From last week" goes as a whole.
    fn with_small_words(&self, words: &[&str], mut from: usize) -> usize {
        let is_small =
            |at: usize| words.get(at).is_some_and(|word| self.small.contains(&plain(word)));
        while from > 0 && is_small(from - 1) {
            from -= 1;
        }
        from
    }
}

/// People, tags and folders with one of these words as their name.
async fn names(db: &Db, me: Uuid, words: &[&str]) -> ApiResult<Vec<Meaning>> {
    let plain_words: Vec<_> = words.iter().map(|word| plain(word)).collect();
    // Which words are the name, or the beginning of a part of it.
    let place = |name: &str| {
        let name = plain(name);
        let whole: Vec<_> = name.split_whitespace().collect();
        let all = plain_words.windows(whole.len().max(1)).position(|some| some == whole);
        if let Some(at) = all {
            return Some(at..at + whole.len());
        }
        let is_part = |word: &String| {
            word.chars().count() >= SHORT && whole.iter().any(|part| part.starts_with(&**word))
        };
        plain_words.iter().position(is_part).map(|at| at..at + 1)
    };
    let mut found = Vec::new();
    let long: Vec<String> = words
        .iter()
        .filter(|word| word.chars().count() >= SHORT)
        .map(|word| (*word).to_owned())
        .collect();
    let drives = search::drives_with(db, me).await?;
    for person in search::changing(db, &drives, &long).await? {
        found.extend(place(&person.name).map(|at| (at, Filter::By, person.id.to_string())));
    }
    for person in search::sharing_with(db, me).await? {
        found.extend(place(&person.name).map(|at| (at, Filter::From, person.id.to_string())));
    }
    for tag in tags::list(db, me).await? {
        found.extend(place(&tag.name).map(|at| (at, Filter::Tag, tag.id.to_string())));
    }
    // A folder only with its whole name, and only if something else is looked for in it.
    for (at, word) in words.iter().enumerate().filter(|_| words.len() > 1) {
        let wanted =
            Wanted { text: (*word).to_owned(), what: Some("folder".into()), ..Wanted::default() };
        let ids: Vec<_> = search::find(db, me, &wanted, 20).await?.items;
        let ids: Vec<_> = ids.into_iter().map(|folder| folder.id).collect();
        let named = search::names(db, &ids).await?.into_iter();
        let named: Vec<_> =
            named.filter(|it| plain(&it.name) == plain(word)).map(|it| it.id).collect();
        // The first one that was found is the best one.
        let best = ids.iter().find(|id| named.contains(id));
        found.extend(best.map(|id| (at..at + 1, Filter::In, id.to_string())));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn read(language: &str, text: &str) -> Vec<(Filter, String)> {
        let book = Book::of(Language::named(language).unwrap(), date!(2026 - 12 - 29));
        let words: Vec<_> = text.split_whitespace().collect();
        book.read(&words).into_iter().map(|(_, filter, value)| (filter, value)).collect()
    }

    #[test]
    fn words_that_could_be_a_filter() {
        use Filter::{Date, Opened, Size, Starred, Type};
        for (language, text, filters) in [
            ("en", "invoice pdf last week", vec![(Type, "pdf"), (Date, "last-week")]),
            ("en", "Photos march 2025", vec![(Type, "picture"), (Date, "2025-03")]),
            ("en", "plan 14 March 2025", vec![(Date, "2025-03-14")]),
            ("en", "plan 14.3.2025 .docx", vec![(Date, "2025-03-14"), (Type, ".docx")]),
            ("en", "2025-03", vec![(Date, "2025-03")]),
            ("en", "never opened", vec![(Opened, "never")]),
            ("en", "opened yesterday", vec![(Opened, "yesterday")]),
            ("en", "spreadsh", vec![(Type, "sheet")]),
            (
                "en",
                "big starred videos",
                vec![(Size, "100000000-"), (Starred, "true"), (Type, "video")],
            ),
            ("en", "spreadsh holiday", vec![]), // only the last word is still being typed
            ("en", "a boat 99 1234 32.13.2025", vec![]),
            ("de", "Rechnung letzte Woche", vec![(Date, "last-week")]),
            ("de", "Bilder März 2025", vec![(Type, "picture"), (Date, "2025-03")]),
            ("de", "last week", vec![(Date, "last-week")]),
            ("ar", "صور الاسبوع الماضي", vec![(Type, "picture"), (Date, "last-week")]),
        ] {
            let filters: Vec<_> =
                filters.into_iter().map(|(filter, v)| (filter, v.to_owned())).collect();
            assert_eq!(read(language, text), filters, "{text}");
        }
    }

    #[test]
    fn small_words_go_with_it() {
        let book = Book::of(Language::ENGLISH, date!(2026 - 12 - 29));
        assert_eq!(book.with_small_words(&["plan", "from", "the", "2025"], 3), 1);
        assert_eq!(book.with_small_words(&["2025"], 0), 0);
    }
}
