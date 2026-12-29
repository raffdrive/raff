//! What a search can be narrowed down to right now, with how much each choice would find.

use std::collections::HashMap;

use axkit::prelude::*;
use raff_db::search::{self, Match, Matches};
use raff_db::{Db, drives, tags};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::filters::{Days, Filter, Filters, KINDS, sizes};
use crate::labels;
use crate::looking::Looking;
use crate::search::fitting;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Choice {
    /// What to write into the address.
    value: String,
    label: String,
    /// So much is left after choosing it.
    count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
struct Menu {
    filter: Filter,
    choices: Vec<Choice>,
}

/// A filter that is on.
#[derive(Debug, Serialize, ToSchema)]
struct Active {
    filter: Filter,
    value: String,
    label: String,
    /// So much would be found without it.
    without: usize,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Narrow {
    active: Vec<Active>,
    /// Only those with something to choose from.
    menus: Vec<Menu>,
    /// So much is found, by name or by what is inside.
    count: usize,
    /// There is so much that nobody counted to the end: every number is the least that there is.
    is_more: bool,
}

/// Nobody counts further.
const MOST: usize = 10_000;
/// So many people and tags are offered, those with the most first.
const LONGEST: usize = 12;
const DATES: [&str; 6] =
    ["today", "yesterday", "last-7-days", "last-30-days", "this-year", "last-year"];
const SIZES: [&str; 5] =
    ["-1000000", "1000000-10000000", "10000000-100000000", "100000000-1000000000", "1000000000-"];

/// The filters that are on, and what else this search can be narrowed down to. What would find
/// nothing is not offered.
#[get("/api/search/filters")]
async fn search_filters(
    State(db): State<Db>,
    State(looking): State<Looking>,
    me: LoggedIn,
    Query(filters): Query<Filters>,
) -> ApiResult<Json<Narrow>> {
    let person = me.session.person;
    let all = fitting(&db, &looking, &me, &filters, MOST).await?;
    let mut is_more = !all.is_all;
    let mut active = Vec::new();
    // Whoever changes a filter wants to know what is there without it.
    let mut without: Vec<(Filter, Matches)> = Vec::new();
    for (filter, value) in filters.active() {
        let name = labels::name(&db, person, filter, &value).await?;
        let found = fitting(&db, &looking, &me, &filters.with(filter, None), MOST).await?;
        is_more |= !found.is_all;
        let label = labels::alone(filter, &value, name);
        active.push(Active { filter, value, label, without: found.items.len() });
        without.push((filter, found));
    }
    let times = Times::of(&db, &filters).await?;
    let mut menus = Vec::new();
    for filter in [
        Filter::Type,
        Filter::Date,
        Filter::By,
        Filter::From,
        Filter::In,
        Filter::Tag,
        Filter::Size,
        Filter::Opened,
        Filter::Starred,
    ] {
        let is_on = without.iter().find(|(other, _)| *other == filter);
        let found = &is_on.map_or(&all, |(_, found)| found).items;
        let choices = match filter {
            Filter::Type => kinds(found),
            Filter::Date => times.choices(found, |it| Some(it.changed_at)),
            Filter::Opened => opened(found, &times),
            Filter::Size => by_size(found),
            Filter::By => changed_by(&db, found).await?,
            Filter::From => shared_by(&db, &looking, &me, &filters).await?,
            Filter::Tag => with_tag(&db, person, found).await?,
            Filter::In => in_drive(&db, person, found).await?,
            Filter::Starred => {
                let count = found.iter().filter(|it| it.is_starred).count();
                vec![choice("true", labels::say("Starred"), count)]
            }
            // This one begins at a file, not here.
            Filter::Like => vec![],
        };
        let choices: Vec<_> = choices.into_iter().filter(|choice| choice.count > 0).collect();
        // Those that change nothing are no choice.
        if is_on.is_some() || choices.iter().any(|choice| choice.count < found.len()) {
            menus.push(Menu { filter, choices });
        }
    }
    Ok(Json(Narrow { active, menus, count: all.items.len(), is_more }))
}

fn choice(value: impl Into<String>, label: String, count: usize) -> Choice {
    Choice { value: value.into(), label, count }
}

fn kinds(found: &[Match]) -> Vec<Choice> {
    let one = |kind: &&str| {
        let count = found.iter().filter(|it| it.what == *kind).count();
        let label = labels::kind(kind).map(labels::say).unwrap_or_default();
        choice(*kind, label, count)
    };
    KINDS.iter().map(one).collect()
}

fn by_size(found: &[Match]) -> Vec<Choice> {
    let one = |value: &&str| {
        let (least, most) = sizes(value).unwrap_or_default();
        let is_so_big = |it: &&Match| {
            it.what != "folder"
                && least.is_none_or(|least| it.bytes >= least)
                && most.is_none_or(|most| it.bytes <= most)
        };
        choice(*value, labels::size(value), found.iter().filter(is_so_big).count())
    };
    SIZES.iter().map(one).collect()
}

/// When the last days, weeks and years begin and end there.
struct Times(Vec<(&'static str, Option<OffsetDateTime>, Option<OffsetDateTime>)>);

impl Times {
    async fn of(db: &Db, filters: &Filters) -> ApiResult<Self> {
        let (today, zone) = search::today(db, filters.zone.as_deref().unwrap_or_default()).await?;
        let days = DATES.iter().filter_map(|word| Days::of(word, today));
        let days: Vec<_> = days.flat_map(|days| [days.first, days.end]).collect();
        let at = search::beginning(db, &zone, &days).await?;
        let spans = at.as_chunks().0.iter().map(|[since, until]| (*since, *until));
        Ok(Self(
            DATES.iter().zip(spans).map(|(word, (since, until))| (*word, since, until)).collect(),
        ))
    }

    fn choices(&self, found: &[Match], at: fn(&Match) -> Option<OffsetDateTime>) -> Vec<Choice> {
        let one = |(word, since, until): &(&str, _, _)| {
            let is_then = |it: &&Match| at(it).is_some() && at(it) >= *since && at(it) < *until;
            choice(*word, labels::when(word), found.iter().filter(is_then).count())
        };
        self.0.iter().map(one).collect()
    }
}

fn opened(found: &[Match], times: &Times) -> Vec<Choice> {
    let never = found.iter().filter(|it| it.what != "folder" && it.opened_at.is_none()).count();
    let mut all = times.choices(found, |it| it.opened_at);
    all.push(choice("never", labels::when("never"), never));
    all
}

async fn changed_by(db: &Db, found: &[Match]) -> ApiResult<Vec<Choice>> {
    let mut counts: HashMap<Uuid, usize> = HashMap::new();
    for person in found.iter().filter_map(|it| it.changed_by) {
        *counts.entry(person).or_default() += 1;
    }
    let most = biggest(counts.into_iter().map(|(id, count)| (count, id)).collect());
    let ids: Vec<_> = most.iter().map(|(_, id)| *id).collect();
    let names = search::people(db, &ids).await?.into_iter();
    let names: HashMap<_, _> = names.map(|it| (it.id, it.name)).collect();
    let one = |(count, id): &(usize, Uuid)| Some(choice(*id, names.get(id)?.clone(), *count));
    Ok(most.iter().filter_map(one).collect())
}

/// This one has to be looked up for everybody: it is about the folders above.
async fn shared_by(
    db: &Db,
    looking: &Looking,
    me: &LoggedIn,
    filters: &Filters,
) -> ApiResult<Vec<Choice>> {
    let mut choices = Vec::new();
    for person in search::sharing_with(db, me.session.person).await?.into_iter().take(LONGEST) {
        let filters = filters.with(Filter::From, Some(&person.id.to_string()));
        let found = fitting(db, looking, me, &filters, MOST).await?;
        choices.push(choice(person.id, person.name, found.items.len()));
    }
    Ok(choices)
}

async fn with_tag(db: &Db, me: Uuid, found: &[Match]) -> ApiResult<Vec<Choice>> {
    let ids: Vec<_> = found.iter().map(|it| it.id).collect();
    let counts = search::tagged(db, me, &ids).await?;
    let all = tags::list(db, me).await?.into_iter().filter_map(|tag| {
        Some(choice(tag.id, tag.name, usize::try_from(*counts.get(&tag.id)?).ok()?))
    });
    Ok(biggest(all.map(|tag| (tag.count, tag)).collect()).into_iter().map(|(_, tag)| tag).collect())
}

async fn in_drive(db: &Db, me: Uuid, found: &[Match]) -> ApiResult<Vec<Choice>> {
    let drives = drives::of_person(db, me).await?.into_iter().map(|drive| {
        let count = found.iter().filter(|it| it.drive == drive.id).count();
        choice(drive.folder, labels::drive_name(&drive), count)
    });
    Ok(drives.collect())
}

/// Those with the most, first.
fn biggest<T>(mut all: Vec<(usize, T)>) -> Vec<(usize, T)> {
    all.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    all.truncate(LONGEST);
    all
}
