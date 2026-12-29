//! What a search can be narrowed down to. The same words are in the address of the website, in the
//! API and in a saved search, so "the last 7 days" still means that a month later.

use axkit::prelude::*;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::search::{self, Opened, Span, Wanted};
use serde::{Deserialize, Serialize};
use time::{Date, Duration, Month};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::need;

/// What to look for. Everything can be left out.
#[derive(Debug, Clone, Default, Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
#[serde(default)]
pub struct Filters {
    /// Any words, in any order.
    pub text: String,
    /// Only below this folder. The top folder of a drive means the whole drive.
    #[serde(rename = "in")]
    pub folder: Option<Uuid>,
    /// `folder`, `pdf`, `doc`, `sheet`, `picture`, `video`, `sound`, `text`, `zip`, `other`, or the
    /// end of a name, such as `.docx`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// When it was changed: `today`, `yesterday`, `last-7-days`, `last-30-days`, `this-week`,
    /// `last-week`, `this-month`, `last-month`, `this-year`, `last-year`, a day such as `2026-03-14`,
    /// a month `2026-03`, a year `2026`, or from one until the other `2026-03-14..2026-04`.
    pub date: Option<String>,
    /// When I opened it, in the same words, or `never`.
    pub opened: Option<String>,
    /// The person who changed it last.
    pub by: Option<Uuid>,
    /// The person who shared it with me.
    pub from: Option<Uuid>,
    /// One of my tags.
    pub tag: Option<Uuid>,
    /// From so many bytes to so many: `1000000-5000000`, `1000000-` or `-5000000`.
    pub size: Option<String>,
    /// Only what I starred.
    pub starred: bool,
    /// Only what is about the same as this file, whatever the words are.
    pub like: Option<Uuid>,
    /// Where I am, such as `Europe/Berlin`, to know when a day begins.
    pub zone: Option<String>,
}

/// One of them, with the name that it has in the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    In,
    Type,
    Date,
    Opened,
    By,
    From,
    Tag,
    Size,
    Starred,
    Like,
}

pub const KINDS: [&str; 10] =
    ["folder", "pdf", "doc", "sheet", "picture", "video", "sound", "text", "zip", "other"];

impl Filters {
    pub fn text(&self) -> String {
        // A longer one would make everybody else wait.
        let text: String = self.text.chars().take(200).collect();
        // No name can have this letter, and Postgres refuses it.
        raff_core::name::normal(&text).replace('\0', " ").trim().to_owned()
    }

    /// Each filter that says something, with what it says.
    pub fn active(&self) -> Vec<(Filter, String)> {
        let id = |id: &Option<Uuid>| id.as_ref().map(Uuid::to_string);
        let all = [
            (Filter::In, id(&self.folder)),
            (Filter::Type, self.kind.clone()),
            (Filter::Date, self.date.clone()),
            (Filter::Opened, self.opened.clone()),
            (Filter::By, id(&self.by)),
            (Filter::From, id(&self.from)),
            (Filter::Tag, id(&self.tag)),
            (Filter::Size, self.size.clone()),
            (Filter::Starred, self.starred.then(|| "true".to_owned())),
            (Filter::Like, id(&self.like)),
        ];
        all.into_iter().filter_map(|(filter, value)| Some((filter, value?))).collect()
    }

    /// The same with another value for one of them. Nothing takes it away.
    pub fn with(&self, filter: Filter, value: Option<&str>) -> Self {
        let mut new = self.clone();
        let text = value.map(str::to_owned);
        let id = value.and_then(|value| value.parse().ok());
        match filter {
            Filter::In => new.folder = id,
            Filter::Type => new.kind = text,
            Filter::Date => new.date = text,
            Filter::Opened => new.opened = text,
            Filter::By => new.by = id,
            Filter::From => new.from = id,
            Filter::Tag => new.tag = id,
            Filter::Size => new.size = text,
            Filter::Starred => new.starred = value.is_some(),
            Filter::Like => new.like = id,
        }
        new
    }

    /// Is there anything besides the text, the folder and the file that others are like?
    pub fn is_narrow(&self) -> bool {
        self.active().iter().any(|(filter, _)| !matches!(filter, Filter::In | Filter::Like))
    }

    /// With all of it looked up. Nobody can ask for a folder that is closed for them.
    pub async fn wanted(&self, db: &Db, me: &LoggedIn) -> ApiResult<Wanted> {
        if let Some(folder) = self.folder {
            need(db, me, folder, Level::View).await?;
        }
        let kind = self.kind.as_deref().filter(|kind| !kind.is_empty());
        let (what, ending) = match kind {
            Some(kind) if KINDS.contains(&kind) => (Some(kind.to_owned()), None),
            Some(end) if end.starts_with('.') && end.len() <= 20 && !end.contains('\0') => {
                (None, Some(end.to_owned()))
            }
            Some(_) => return Err(unknown()),
            None => (None, None),
        };
        let (least_bytes, most_bytes) = match &self.size {
            Some(size) => sizes(size).ok_or_else(unknown)?,
            None => (None, None),
        };
        let is_never = self.opened.as_deref() == Some("never");
        let opened = self.opened.as_deref().filter(|_| !is_never);
        let [changed, opened] = self.spans(db, [self.date.as_deref(), opened]).await?;
        Ok(Wanted {
            text: self.text(),
            folder: self.folder,
            what,
            ending,
            changed: changed.unwrap_or_default(),
            changed_by: self.by,
            shared_by: self.from,
            tag: self.tag,
            is_starred: self.starred,
            opened: match opened {
                _ if is_never => Opened::Never,
                Some(span) => Opened::In(span),
                None => Opened::DoesNotMatter,
            },
            least_bytes,
            most_bytes,
        })
    }

    async fn spans(&self, db: &Db, words: [Option<&str>; 2]) -> ApiResult<[Option<Span>; 2]> {
        if words == [None, None] {
            return Ok([None, None]);
        }
        let (today, zone) = search::today(db, self.zone.as_deref().unwrap_or_default()).await?;
        let mut days = Vec::new();
        for word in words {
            let found = word.map(|word| Days::of(word, today).ok_or_else(unknown)).transpose()?;
            days.extend([found.and_then(|it| it.first), found.and_then(|it| it.end)]);
        }
        let at = search::beginning(db, &zone, &days).await?;
        let span = |n: usize| {
            words.get(n).copied().flatten()?;
            let at = |n| at.get(n).copied().flatten();
            Some(Span { since: at(2 * n), until: at(2 * n + 1) })
        };
        Ok([span(0), span(1)])
    }
}

fn unknown() -> ApiError {
    ApiError::bad_request("This filter does not exist.")
}

/// "1000-5000" is from 1,000 to 5,000.
pub fn sizes(text: &str) -> Option<(Option<i64>, Option<i64>)> {
    let (least, most) = text.split_once('-')?;
    let bytes = |text: &str| match text {
        "" => Some(None),
        text if text.bytes().all(|it| it.is_ascii_digit()) => text.parse().ok().map(Some),
        _ => None,
    };
    Some((bytes(least)?, bytes(most)?))
}

/// From the first day until the day before the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Days {
    pub first: Option<Date>,
    pub end: Option<Date>,
}

impl Days {
    pub fn of(word: &str, today: Date) -> Option<Self> {
        let days = |days| today.checked_add(Duration::days(days));
        let monday = days(-i64::from(today.weekday().number_days_from_monday()))?;
        let month = today.replace_day(1).ok()?;
        let year = month.replace_month(Month::January).ok()?;
        let (first, end) = match word {
            "today" => (today, days(1)?),
            "yesterday" => (days(-1)?, today),
            "last-7-days" => (days(-6)?, days(1)?),
            "last-30-days" => (days(-29)?, days(1)?),
            "this-week" => (monday, monday.checked_add(Duration::weeks(1))?),
            "last-week" => (monday.checked_sub(Duration::weeks(1))?, monday),
            "this-month" => (month, next_month(month)?),
            "last-month" => (month.previous_day()?.replace_day(1).ok()?, month),
            "this-year" => (year, year.replace_year(year.year() + 1).ok()?),
            "last-year" => (year.replace_year(year.year() - 1).ok()?, year),
            word => {
                let (first, last) = word.split_once("..").unwrap_or((word, word));
                let first = if first.is_empty() { None } else { Some(written(first)?.0) };
                let end = if last.is_empty() { None } else { Some(written(last)?.1) };
                return (first.is_some() || end.is_some()).then_some(Self { first, end });
            }
        };
        Some(Self { first: Some(first), end: Some(end) })
    }
}

fn next_month(month: Date) -> Option<Date> {
    month.checked_add(Duration::days(31))?.replace_day(1).ok()
}

/// "2026", "2026-03" or "2026-03-14": its first day, and the first one after it.
fn written(text: &str) -> Option<(Date, Date)> {
    let mut parts = text.split('-');
    let year = parts.next().filter(|year| year.len() == 4)?.parse().ok()?;
    let mut two = || match parts.next() {
        Some(part) if part.len() == 2 => part.parse().ok().map(Some),
        Some(_) => None,
        None => Some(None),
    };
    let (month, day): (Option<u8>, Option<u8>) = (two()?, two()?);
    if parts.next().is_some() {
        return None;
    }
    let first = |month: u8, day| Date::from_calendar_date(year, month.try_into().ok()?, day).ok();
    match (month, day) {
        (Some(month), Some(day)) => {
            let day = first(month, day)?;
            Some((day, day.next_day()?))
        }
        (Some(month), _) => Some((first(month, 1)?, next_month(first(month, 1)?)?)),
        (None, _) => {
            let new_year = first(1, 1)?;
            Some((new_year, new_year.replace_year(new_year.year() + 1).ok()?))
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn words_become_days() {
        // A Tuesday.
        let today = date!(2026 - 12 - 29);
        let days = |word| Days::of(word, today).map(|it| (it.first.unwrap(), it.end.unwrap()));
        for (word, first, end) in [
            ("today", date!(2026 - 12 - 29), date!(2026 - 12 - 30)),
            ("yesterday", date!(2026 - 12 - 28), date!(2026 - 12 - 29)),
            ("last-7-days", date!(2026 - 12 - 23), date!(2026 - 12 - 30)),
            ("last-30-days", date!(2026 - 11 - 30), date!(2026 - 12 - 30)),
            ("this-week", date!(2026 - 12 - 28), date!(2027 - 01 - 04)),
            ("last-week", date!(2026 - 12 - 21), date!(2026 - 12 - 28)),
            ("this-month", date!(2026 - 12 - 01), date!(2027 - 01 - 01)),
            ("last-month", date!(2026 - 11 - 01), date!(2026 - 12 - 01)),
            ("this-year", date!(2026 - 01 - 01), date!(2027 - 01 - 01)),
            ("last-year", date!(2025 - 01 - 01), date!(2026 - 01 - 01)),
            ("2024", date!(2024 - 01 - 01), date!(2025 - 01 - 01)),
            ("2024-02", date!(2024 - 02 - 01), date!(2024 - 03 - 01)),
            ("2024-02-29", date!(2024 - 02 - 29), date!(2024 - 03 - 01)),
            ("2024-02-29..2024-04", date!(2024 - 02 - 29), date!(2024 - 05 - 01)),
        ] {
            assert_eq!(days(word), Some((first, end)), "{word}");
        }
        let open = Days { first: Some(date!(2024 - 01 - 01)), end: None };
        assert_eq!(Days::of("2024..", today), Some(open));
        for wrong in ["", "soon", "2024-13", "2024-02-30", "24", "2024-1", "2024-01-01-01", "a..b"]
        {
            assert_eq!(Days::of(wrong, today), None, "{wrong}");
        }
    }

    #[test]
    fn sizes_have_a_beginning_or_an_end() {
        assert_eq!(sizes("1000-5000"), Some((Some(1000), Some(5000))));
        assert_eq!(sizes("-5000"), Some((None, Some(5000))));
        assert_eq!(sizes("1000-"), Some((Some(1000), None)));
        for wrong in ["1000", "a-b", "-1-2", "99999999999999999999-"] {
            assert_eq!(sizes(wrong), None, "{wrong}");
        }
    }
}
