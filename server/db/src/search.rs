//! Finds files and folders by their name and by filters, in everything that somebody may open.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use sqlx::{PgConnection, PgExecutor, Result, query, query_as, query_scalar};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::Db;
use crate::people::as_typed;

/// What somebody looks for. What is empty does not matter.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    /// Parts of words in the name, in any order. With one or two letters only names that begin with
    /// them.
    pub text: String,
    /// Only what is somewhere below this folder. Whoever asks may open it.
    pub folder: Option<Uuid>,
    /// `folder`, `other` or a [`crate::looking::FileKind`].
    pub what: Option<String>,
    /// How the name ends, such as `.docx`.
    pub ending: Option<String>,
    pub changed: Span,
    pub changed_by: Option<Uuid>,
    /// Only what this person shared with me.
    pub shared_by: Option<Uuid>,
    pub tag: Option<Uuid>,
    pub is_starred: bool,
    pub opened: Opened,
    pub least_bytes: Option<i64>,
    pub most_bytes: Option<i64>,
}

/// From one moment until right before the other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    pub since: Option<OffsetDateTime>,
    pub until: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Opened {
    #[default]
    DoesNotMatter,
    /// I never did.
    Never,
    In(Span),
}

/// Something that fits.
#[derive(Debug, Clone)]
pub struct Match {
    pub id: Uuid,
    pub drive: Uuid,
    pub what: String,
    pub bytes: i64,
    pub changed_at: OffsetDateTime,
    pub changed_by: Option<Uuid>,
    pub is_starred: bool,
    pub opened_at: Option<OffsetDateTime>,
}

#[derive(Debug, Default)]
pub struct Matches {
    /// First those whose name begins with the text, then the newest.
    pub items: Vec<Match>,
    /// Nothing is missing.
    pub is_all: bool,
}

/// Where to look.
#[derive(Debug, Default)]
struct Places {
    /// What was opened for me. Everything below it is open too.
    mine: Vec<Uuid>,
    /// In all of these drives.
    drives: Vec<Uuid>,
    /// Only among these files and folders.
    ids: Vec<Uuid>,
}

/// More than this is not looked at below one folder. Then the whole drive is quicker.
const SMALL_FOLDER: i64 = 10_000;
/// So many of the best ones in each drive are looked at. If that is not enough, so many.
const LOOKED_AT: [i64; 2] = [1_000, 20_000];
/// Postgres finds a part of a name only by three letters or more.
const SHORT: usize = 3;

/// Everything that fits, at most so many.
pub async fn find(db: &Db, person: Uuid, wanted: &Wanted, most: usize) -> Result<Matches> {
    let mut places = places(db, person, wanted, SMALL_FOLDER).await?;
    if let Some(ids) = marked(db, person, wanted).await? {
        places = Places { mine: places.mine, drives: vec![], ids };
    }
    look(db, person, wanted, &places, most).await
}

/// Those of these files that fit, in the same order.
pub async fn among(db: &Db, person: Uuid, wanted: &Wanted, ids: Vec<Uuid>) -> Result<Vec<Match>> {
    let places = Places { drives: vec![], ids, ..places(db, person, wanted, 0).await? };
    let order: HashMap<_, _> = places.ids.iter().enumerate().map(|(at, id)| (*id, at)).collect();
    let mut found = look(db, person, wanted, &places, usize::MAX).await?.items;
    if let Some(marked) = marked(db, person, wanted).await? {
        let marked: HashSet<_> = marked.into_iter().collect();
        found.retain(|it| marked.contains(&it.id));
    }
    found.sort_by_key(|it| order.get(&it.id).copied());
    Ok(found)
}

async fn places(db: &Db, person: Uuid, wanted: &Wanted, small_folder: i64) -> Result<Places> {
    query_as!(
        Places,
        r#"with recursive mine as (
             select node_id from access where person_id = $1 and ($3::uuid is null or created_by = $3)
             union
             select a.node_id from group_members m join access a using (group_id)
             where m.person_id = $1 and ($3::uuid is null or a.created_by = $3)
           ), start as (
             select n.id, n.drive_id, n.parent_id is null as is_whole
             from (select node_id from mine where $2::uuid is null union all select $2) s
             join nodes n on n.id = s.node_id
           ), below as (
             select id from start where not is_whole
             union
             select n.id from below cross join lateral (
               select id from nodes where parent_id = below.id and trashed_at is null offset 0
             ) n
           ), near as materialized (select id from below limit $4)
           select array(select node_id from mine) as "mine!",
             array(select distinct drive_id from start
                   where is_whole or (select count(*) from near) >= $4) as "drives!",
             array(select id from near) as "ids!""#,
        person,
        wanted.folder,
        wanted.shared_by,
        small_folder
    )
    .fetch_one(db)
    .await
}

/// What this person starred, tagged or opened, if that is asked for. Nobody has very many of these.
async fn marked(db: &Db, person: Uuid, wanted: &Wanted) -> Result<Option<Vec<Uuid>>> {
    let opened = if let Opened::In(span) = wanted.opened { Some(span) } else { None };
    let mut marked = None;
    if opened.is_some() || wanted.is_starred {
        let Span { since, until } = opened.unwrap_or_default();
        let ids = query_scalar!(
            "select node_id from person_nodes
             where person_id = $1 and (not $2 or starred_at is not null)
               and (not $3 or opened_at is not null)
               and ($4::timestamptz is null or opened_at >= $4)
               and ($5::timestamptz is null or opened_at < $5)",
            person,
            wanted.is_starred,
            opened.is_some(),
            since,
            until
        );
        marked = Some(ids.fetch_all(db).await?);
    }
    let Some(tag) = wanted.tag else { return Ok(marked) };
    let tagged = query_scalar!(
        "select node_id from node_tags where tag_id = $2 and person_id = $1",
        person,
        tag
    );
    let mut tagged = tagged.fetch_all(db).await?;
    if let Some(marked) = marked {
        let marked: HashSet<_> = marked.into_iter().collect();
        tagged.retain(|id| marked.contains(id));
    }
    Ok(Some(tagged))
}

async fn look(
    db: &Db,
    person: Uuid,
    wanted: &Wanted,
    places: &Places,
    most: usize,
) -> Result<Matches> {
    // Postgres has to know which filters are empty, or else it makes one plan for all of them.
    let mut db = db.begin().await?;
    query!("select set_config('plan_cache_mode', 'force_custom_plan', true)")
        .fetch_one(&mut *db)
        .await?;
    let mut matches = Matches::default();
    for looked_at in LOOKED_AT {
        matches = best(&mut db, person, wanted, places, looked_at).await?;
        // Many of the best ones can be in a deleted folder, or belong to others.
        if matches.is_all || matches.items.len() >= most {
            break;
        }
    }
    if matches.items.len() > most {
        matches.items.truncate(most);
        matches.is_all = false;
    }
    Ok(matches)
}

async fn best(
    db: &mut PgConnection,
    person: Uuid,
    wanted: &Wanted,
    places: &Places,
    looked_at: i64,
) -> Result<Matches> {
    let (text, mut words) = typed(&wanted.text);
    words.sort_by_key(|word| Reverse(word.chars().count()));
    let is_short = words.first().is_some_and(|word| word.chars().count() < SHORT);
    let begins = (!words.is_empty()).then(|| format!("{text}%"));
    let ending = wanted.ending.as_ref().map(|ending| format!("%{}", as_typed(ending)));
    let first = begins.clone().filter(|_| is_short);
    let words = words.iter().map(|word| format!("%{word}%"));
    let words: Vec<_> = first.into_iter().chain(words).chain(ending).collect();
    let found = query!(
        r#"with recursive found as materialized (
             select n.* from unnest($3::uuid[]) d (id) cross join lateral (
               select id, drive_id, parent_id, name, what, bytes, changed_at, changed_by
             from nodes n
               where n.drive_id = d.id and fits(n, $5, $6, $7, $8, $9, $10, $11)
               order by n.name ilike $12 desc, n.changed_at desc limit $13
             ) n
             union
             select id, drive_id, parent_id, name, what, bytes, changed_at, changed_by
             from nodes n
             where n.id = any($4) and fits(n, $5, $6, $7, $8, $9, $10, $11)
           ), above as (
             select distinct parent_id as id from found
             union
             select n.parent_id from above cross join lateral (
               select parent_id from nodes where id = above.id and parent_id is not null offset 0
             ) n
           ), folders as materialized (
             select n.* from above cross join lateral (
               select id, parent_id from nodes where id = above.id and trashed_at is null offset 0
             ) n
           ), open as (
             -- From the top down: is it open for me, and in the folder?
             select id, id = any($2) as is_mine, $14::uuid is null or id = $14 as is_here
             from folders where parent_id is null
             union all
             select f.id, open.is_mine or f.id = any($2), open.is_here or f.id = $14
             from open join folders f on f.parent_id = open.id
           )
           select looked.at as "looked_at!", best.* from (select count(*) as at from found) looked
           left join (
             select f.id, f.drive_id, f.what, f.bytes, f.changed_at, f.changed_by, mine.opened_at,
               mine.starred_at is not null as is_starred, f.name ilike $12 as begins
             from found f join open on open.id = f.parent_id
             left join person_nodes mine on mine.person_id = $1 and mine.node_id = f.id
             where (open.is_mine or f.id = any($2)) and open.is_here
               and not ($15 and (mine.opened_at is not null or f.what = 'folder'))
           ) best on true
           order by begins desc, changed_at desc, id"#,
        person,
        &places.mine,
        &places.drives,
        &places.ids,
        &words,
        wanted.what,
        wanted.changed.since,
        wanted.changed.until,
        wanted.changed_by,
        wanted.least_bytes,
        wanted.most_bytes,
        begins,
        looked_at,
        wanted.folder,
        wanted.opened == Opened::Never
    );
    let found = found.fetch_all(db).await?;
    let is_all = found.first().is_none_or(|it| it.looked_at < looked_at);
    // Without anything that fits, there is still one line that says how many were looked at.
    let items = found.into_iter().filter_map(|it| {
        Some(Match {
            id: it.id?,
            drive: it.drive_id?,
            what: it.what?,
            bytes: it.bytes?,
            changed_at: it.changed_at?,
            changed_by: it.changed_by,
            is_starred: it.is_starred?,
            opened_at: it.opened_at,
        })
    });
    Ok(Matches { items: items.collect(), is_all })
}

/// The text without its quotes, and each of its words. What is in quotes stays together.
fn typed(text: &str) -> (String, Vec<String>) {
    let text = as_typed(text);
    let mut words = Vec::new();
    for (number, piece) in text.split(['"', '“', '”', '„', '«', '»']).enumerate() {
        let some =
            if number % 2 == 1 { vec![piece.trim()] } else { piece.split_whitespace().collect() };
        words.extend(some.into_iter().filter(|word| !word.is_empty()).map(str::to_owned));
    }
    (words.join(" "), words)
}

/// Somebody that a search can ask for.
#[derive(Debug)]
pub struct Known {
    pub id: Uuid,
    pub name: String,
}

pub async fn people(db: impl PgExecutor<'_>, ids: &[Uuid]) -> Result<Vec<Known>> {
    query_as!(Known, "select id, name from people where id = any($1)", ids).fetch_all(db).await
}

/// Whoever shared something with this person, by name.
pub async fn sharing_with(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Known>> {
    query_as!(
        Known,
        "select p.id, p.name from people p where p.id <> $1 and p.id in (
           select created_by from access where person_id = $1
           union all
           select a.created_by from group_members m join access a using (group_id)
           where m.person_id = $1
         ) order by p.name collate by_name, p.id limit 100",
        person
    )
    .fetch_all(db)
    .await
}

/// What these files and folders are called.
pub async fn names(db: impl PgExecutor<'_>, ids: &[Uuid]) -> Result<Vec<Known>> {
    query_as!(Known, "select id, name from nodes where id = any($1)", ids).fetch_all(db).await
}

/// Whoever changed something in these drives and has one of these parts in the name, at most 5.
pub async fn changing(
    db: impl PgExecutor<'_>,
    drives: &[Uuid],
    parts: &[String],
) -> Result<Vec<Known>> {
    let parts: Vec<_> = parts.iter().map(|part| format!("%{}%", as_typed(part))).collect();
    query_as!(
        Known,
        "select id, name from (
           select id, name from people p
           where name || ' ' || email ilike any($2) and name ilike any($2) limit 1000
         ) p
         where exists (
           select from unnest($1::uuid[]) d (id) cross join lateral (
             select from nodes n
             where n.drive_id = d.id and n.changed_by = p.id and n.trashed_at is null limit 1
           ) something
         ) order by name limit 5",
        drives,
        &parts
    )
    .fetch_all(db)
    .await
}

/// How many of these files and folders each of them shared with this person.
pub async fn shared(
    db: impl PgExecutor<'_>,
    person: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, i64>> {
    let shared = query!(
        r#"with recursive shared as (
             select node_id, created_by from access where person_id = $1
             union
             select a.node_id, a.created_by from group_members m join access a using (group_id)
             where m.person_id = $1
           ), found as materialized (
             select id, parent_id from nodes where id = any($2)
           ), above as (
             select distinct parent_id as start, parent_id as id from found
             union
             select above.start, n.parent_id from above cross join lateral (
               select parent_id from nodes where id = above.id and parent_id is not null offset 0
             ) n
           )
           select by as "by!", count(*) as "count!" from (
             select found.id, s.created_by as by from found join shared s on s.node_id = found.id
             union
             select found.id, s.created_by from found
             join above on above.start = found.parent_id join shared s on s.node_id = above.id
           ) them where by <> $1 group by by"#,
        person,
        ids
    );
    Ok(shared.fetch_all(db).await?.into_iter().map(|it| (it.by, it.count)).collect())
}

/// How many of these files and folders have each tag of this person.
pub async fn tagged(
    db: impl PgExecutor<'_>,
    person: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, i64>> {
    let tagged = query!(
        r#"select tag_id, count(*) as "count!" from node_tags
           where person_id = $1 and node_id = any($2) group by tag_id"#,
        person,
        ids
    );
    Ok(tagged.fetch_all(db).await?.into_iter().map(|it| (it.tag_id, it.count)).collect())
}

/// What day it is there. A place that nobody knows is at UTC.
pub async fn today(db: &Db, zone: &str) -> Result<(Date, String)> {
    let today = async |zone: &str| {
        query_scalar!(r#"select (now() at time zone $1::text)::date as "today!""#, zone)
            .fetch_one(db)
            .await
    };
    // To look into the list of all places first takes longer than most searches.
    let zone = if zone.is_empty() { "UTC" } else { zone };
    match today(zone).await {
        Err(sqlx::Error::Database(_)) => Ok((today("UTC").await?, "UTC".into())),
        day => Ok((day?, zone.into())),
    }
}

/// When these days begin there.
pub async fn beginning(
    db: impl PgExecutor<'_>,
    zone: &str,
    days: &[Option<Date>],
) -> Result<Vec<Option<OffsetDateTime>>> {
    query_scalar!(
        "select day::timestamp at time zone $1 from unnest($2::date[]) with ordinality d (day, at)
         order by at",
        zone,
        days as _
    )
    .fetch_all(db)
    .await
}

/// What the search calls the contents of these files: "drive-hash".
pub async fn keys(db: impl PgExecutor<'_>, files: &[Uuid]) -> Result<Vec<String>> {
    query_scalar!(
        r#"select distinct c.drive_id || '-' || encode(c.hash, 'hex') as "key!"
           from nodes n join versions v on v.id = n.version_id join contents c on c.id = v.content_id
           where n.id = any($1)"#,
        files
    )
    .fetch_all(db)
    .await
}

/// Every drive in which this person can open something.
pub async fn drives_with(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select distinct n.drive_id from (
           select node_id from access where person_id = $1
           union all
           select a.node_id from group_members m join access a using (group_id)
           where m.person_id = $1
         ) mine join nodes n on n.id = mine.node_id",
        person
    )
    .fetch_all(db)
    .await
}

/// Nobody needs more copies of one file than this.
pub const COPIES: usize = 1_000;

/// The files with these contents, in the same order, each with its key: of each at most [`COPIES`],
/// the newest ones. This does not ask who may open them.
pub async fn with_contents(
    db: impl PgExecutor<'_>,
    keys: &[String],
) -> Result<Vec<(Uuid, String)>> {
    let found = query!(
        r#"select n.id, asked.key as "key!"
           from unnest($1::text[]) with ordinality asked (key, at)
           join contents c on c.drive_id = left(asked.key, 36)::uuid
             and c.hash = decode(substr(asked.key, 38), 'hex')
           cross join lateral (
             select n.id, n.changed_at from versions v join nodes n on n.version_id = v.id
             where v.content_id = c.id and n.trashed_at is null
             order by n.changed_at desc, n.id limit $2
           ) n
           order by asked.at, n.changed_at desc, n.id"#,
        keys,
        i64::try_from(COPIES).unwrap_or(i64::MAX)
    );
    Ok(found.fetch_all(db).await?.into_iter().map(|it| (it.id, it.key)).collect())
}
