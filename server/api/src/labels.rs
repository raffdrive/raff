//! What a filter is called, in the language of whoever asks.

use raff_db::search::{self, Known};
use raff_db::{Db, Error, drives, files, tags};
use uuid::Uuid;

use crate::filters::{Filter, sizes};
use crate::languages::Language;

pub fn say(english: &str) -> String {
    Language::asked().say(english, &[])
}

const MONTHS: &str = "January, February, March, April, May, June, July, August, September, October, November, December";

/// The names of all months, from the first to the last.
pub fn months(language: Language) -> Vec<String> {
    language.say(MONTHS, &[]).split(", ").map(str::to_owned).collect()
}

/// The plain name: "Last week", "PDFs", "Layla". Empty if it is not there any more.
pub async fn name(db: &Db, me: Uuid, filter: Filter, value: &str) -> Result<String, Error> {
    let id = value.parse().unwrap_or_default();
    let first = |all: Vec<Known>| all.into_iter().next().map(|it| it.name);
    Ok(match filter {
        Filter::In => place(db, me, id).await?,
        Filter::By | Filter::From => first(search::people(db, &[id]).await?).unwrap_or_default(),
        Filter::Tag => {
            let mut tags = tags::list(db, me).await?.into_iter();
            tags.find(|tag| tag.id == id).map(|tag| tag.name).unwrap_or_default()
        }
        Filter::Type => kind(value).map_or_else(|| value.to_owned(), say),
        Filter::Date | Filter::Opened => when(value),
        Filter::Size => size(value),
        Filter::Starred => say("Starred"),
        Filter::Like => files::find(db, me, id).await?.map(|it| it.name).unwrap_or_default(),
    })
}

/// The same for standing alone, where nothing else says what it is about: "Modified by Layla".
pub fn alone(filter: Filter, value: &str, name: String) -> String {
    let language = Language::asked();
    match filter {
        Filter::By => language.say("Modified by {name}", &[("name", &name)]),
        Filter::From => language.say("Shared by {name}", &[("name", &name)]),
        Filter::Like => language.say("Similar to {name}", &[("name", &name)]),
        Filter::Opened if value != "never" => language.say("Opened: {when}", &[("when", &name)]),
        _ => name,
    }
}

async fn place(db: &Db, me: Uuid, folder: Uuid) -> Result<String, Error> {
    let drives = drives::of_person(db, me).await?;
    if let Some(drive) = drives.iter().find(|drive| drive.folder == folder) {
        return Ok(drive_name(drive));
    }
    Ok(files::find(db, me, folder).await?.map(|it| it.name).unwrap_or_default())
}

pub fn drive_name(drive: &drives::Drive) -> String {
    if drive.is_mine { say("My files") } else { drive.name.clone() }
}

pub fn kind(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "folder" => "Folders",
        "pdf" => "PDFs",
        "doc" => "Documents",
        "sheet" => "Tables",
        "picture" => "Pictures",
        "video" => "Videos",
        "sound" => "Music",
        "text" => "Texts",
        "zip" => "Zip files",
        "other" => "Other files",
        _ => return None,
    })
}

/// Those that are the same words as long as nobody changes them.
pub const TIMES: [(&str, &str); 10] = [
    ("today", "Today"),
    ("yesterday", "Yesterday"),
    ("last-7-days", "Last 7 days"),
    ("last-30-days", "Last 30 days"),
    ("this-week", "This week"),
    ("last-week", "Last week"),
    ("this-month", "This month"),
    ("last-month", "Last month"),
    ("this-year", "This year"),
    ("last-year", "Last year"),
];

pub fn when(value: &str) -> String {
    let language = Language::asked();
    if value == "never" {
        return say("Never opened");
    }
    if let Some((_, name)) = TIMES.iter().find(|(word, _)| *word == value) {
        return say(name);
    }
    match value.split_once("..") {
        None => day(value),
        Some((first, "")) => language.say("Since {when}", &[("when", &day(first))]),
        Some(("", last)) => language.say("Until {when}", &[("when", &day(last))]),
        Some((first, last)) => {
            language.say("{from} to {to}", &[("from", &day(first)), ("to", &day(last))])
        }
    }
}

/// "2026-03-14" is "14 March 2026", and "2026-03" only "March 2026".
fn day(text: &str) -> String {
    let language = Language::asked();
    let mut parts = text.split('-');
    let year = parts.next().unwrap_or_default();
    let month = parts.next().and_then(|month| month.parse::<usize>().ok());
    let month = month.and_then(|month| months(language).into_iter().nth(month.checked_sub(1)?));
    let Some(month) = month else { return year.to_owned() };
    let Some(day) = parts.next() else {
        return language.say("{month} {year}", &[("month", &month), ("year", year)]);
    };
    let day = day.trim_start_matches('0');
    language.say("{day} {month} {year}", &[("day", day), ("month", &month), ("year", year)])
}

pub fn size(value: &str) -> String {
    let language = Language::asked();
    match sizes(value) {
        Some((Some(least), None)) => language.say("Over {size}", &[("size", &bytes(least))]),
        Some((None, Some(most))) => language.say("Under {size}", &[("size", &bytes(most))]),
        Some((Some(least), Some(most))) => {
            language.say("{from} to {to}", &[("from", &bytes(least)), ("to", &bytes(most))])
        }
        _ => String::new(),
    }
}

fn bytes(bytes: i64) -> String {
    let (unit, one) = match bytes {
        1_000_000_000.. => ("{number} GB", 1_000_000_000),
        1_000_000.. => ("{number} MB", 1_000_000),
        _ => ("{number} kB", 1_000),
    };
    // "1.5 GB", but "15 MB".
    let tenths = (bytes * 10 + one / 2) / one;
    let number = match (tenths / 10, tenths % 10) {
        (whole @ ..10, tenth @ 1..) => format!("{whole}.{tenth}"),
        (whole, _) => whole.to_string(),
    };
    Language::asked().say(unit, &[("number", &number)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_sizes_are_said_like_people_do() {
        for (value, name) in [
            ("last-week", "Last week"),
            ("2026", "2026"),
            ("2026-03", "March 2026"),
            ("2026-03-04", "4 March 2026"),
            ("2026-03..2026-04-01", "March 2026 to 1 April 2026"),
            ("2026..", "Since 2026"),
            ("never", "Never opened"),
        ] {
            assert_eq!(when(value), name);
        }
        for (value, name) in [
            ("1000000-10000000", "1 MB to 10 MB"),
            ("1500000000-", "Over 1.5 GB"),
            ("-1000", "Under 1 kB"),
        ] {
            assert_eq!(size(value), name);
        }
    }
}
