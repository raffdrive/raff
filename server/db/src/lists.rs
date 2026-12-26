//! Lists that are not a folder: what others share with me, what I starred or opened last, and what
//! a search finds.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::Level;
use crate::files::{Above, Item};
use crate::people::as_typed;
use crate::scanning::Scan;

/// A file or folder outside of its folder.
#[derive(Debug, Serialize, ToSchema)]
pub struct Found {
    #[serde(flatten)]
    pub item: Item,
    pub drive: Uuid,
    pub level: Level,
    /// The folder it is in. Nothing if this person may not open that one.
    pub folder: Option<Above>,
}

/// These files and folders, in the same order. What this person may not open is left out, so
/// whoever collects the IDs cannot give away too much.
pub async fn some(db: impl PgExecutor<'_>, person: Uuid, ids: &[Uuid]) -> Result<Vec<Found>> {
    let found = query!(
        r#"select i.id as "id!", i.kind = 'folder' as "is_folder!", i.name as "name!",
             i.bytes as "bytes!", i.changed_at as "changed_at!", i.changed_by, i.scan as "scan: Scan",
             i.shared_with as "shared_with!", i.has_link as "has_link!",
             exists (select from person_nodes p where p.person_id = $1 and p.node_id = i.id
               and p.starred_at is not null) as "is_starred!",
             i.drive_id as "drive!", access.level as "level!", up.id as "folder?", up.name as "folder_name?"
           from unnest($2::uuid[]) with ordinality asked (id, at)
           join items i on i.id = asked.id
           cross join lateral (select access_of($1, i.id) as level offset 0) access
           left join nodes up on up.id = i.parent_id and access_of($1, up.id) is not null
           where access.level is not null
           order by asked.at"#,
        person,
        ids
    );
    let found = found.fetch_all(db).await?.into_iter().map(|it| Found {
        item: Item {
            id: it.id,
            is_folder: it.is_folder,
            name: it.name,
            bytes: it.bytes,
            changed_at: it.changed_at,
            changed_by: it.changed_by,
            scan: it.scan,
            shared_with: it.shared_with,
            has_link: it.has_link,
            is_starred: it.is_starred,
        },
        drive: it.drive,
        level: it.level.into(),
        folder: it.folder.zip(it.folder_name).map(|(id, name)| Above { id, name }),
    });
    Ok(found.collect())
}

/// What others opened for this person or their groups, the newest first. Whole drives are in the
/// list of drives.
pub async fn shared_with(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "with mine as (
           select node_id, created_at from access where person_id = $1 and level < 40
           union all
           select a.node_id, a.created_at from group_members m join access a using (group_id)
           where m.person_id = $1
         )
         select n.id from mine join nodes n on n.id = mine.node_id
         join drives d on d.id = n.drive_id
         where n.parent_id is not null and d.person_id is distinct from $1
         group by n.id order by max(mine.created_at) desc, n.id limit 1000",
        person
    )
    .fetch_all(db)
    .await
}

/// The last ones first.
pub async fn starred(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select node_id from person_nodes where person_id = $1 and starred_at is not null
         order by starred_at desc, node_id limit 1000",
        person
    )
    .fetch_all(db)
    .await
}

/// The last ones first.
pub async fn opened(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select node_id from person_nodes where person_id = $1 and opened_at is not null
         order by opened_at desc limit 100",
        person
    )
    .fetch_all(db)
    .await
}

/// Everything this person made a public link for, the newest first.
pub async fn linked(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select node_id from links where created_by = $1 order by created_at desc limit 1000",
        person
    )
    .fetch_all(db)
    .await
}

pub async fn star(db: impl PgExecutor<'_>, person: Uuid, id: Uuid, is_on: bool) -> Result<()> {
    query!(
        "insert into person_nodes as p (person_id, node_id, starred_at)
         values ($1, $2, case when $3 then now() end)
         on conflict (person_id, node_id)
           do update set starred_at = case when $3 then coalesce(p.starred_at, now()) end",
        person,
        id,
        is_on
    )
    .execute(db)
    .await
    .map(drop)
}

/// Writes down that this person opened it just now.
pub async fn open(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<()> {
    query!(
        "insert into person_nodes (person_id, node_id, opened_at) values ($1, $2, now())
         on conflict (person_id, node_id) do update set opened_at = now()",
        person,
        id
    )
    .execute(db)
    .await
    .map(drop)
}

/// What somebody opened long ago is not "recent" any more.
pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!(
        "delete from person_nodes
         where starred_at is null and opened_at < now() - interval '90 days'"
    )
    .execute(db)
    .await
    .map(drop)
}

/// So many of the names that fit are looked at in every drive.
const MOST_LOOKED_AT: i64 = 10_000;
/// Postgres finds a part of a name only by three letters or more.
const SHORT: usize = 3;

/// Files and folders with all these words in their name, in every drive in which this person can
/// open something. First those that begin with the text, then the newest, at most 100. With one or
/// two letters only names that begin with them.
pub async fn search(db: impl PgExecutor<'_>, person: Uuid, text: &str) -> Result<Vec<Uuid>> {
    let anywhere = |word: &str| format!("%{word}%");
    let text = as_typed(text);
    let words: Vec<_> = text.split_whitespace().collect();
    // The longest word is the rarest one, most of the time.
    let Some(longest) = words.iter().max_by_key(|word| word.chars().count()) else {
        return Ok(vec![]);
    };
    let begins = format!("{text}%");
    let is_short = longest.chars().count() < SHORT;
    let first = if is_short { begins.clone() } else { anywhere(longest) };
    let all: Vec<_> = words.iter().map(|word| anywhere(word)).collect();
    query_scalar!(
        r#"with mine as (
             select node_id from access where person_id = $1
             union all
             select a.node_id from group_members m join access a using (group_id)
             where m.person_id = $1
           ), found as materialized (
             select n.id, n.name ilike $4 as begins, n.changed_at
             from (select distinct drive_id from mine join nodes n on n.id = mine.node_id) d
             cross join lateral (
               select id, name, changed_at from nodes n
               where n.drive_id = d.drive_id and n.name ilike $2 and n.name ilike all ($3)
                 and n.trashed_at is null and n.parent_id is not null
               limit $5
             ) n
           )
           select id from (select * from found order by begins desc, changed_at desc, id) best
           where access_of($1, id) is not null
           limit 100"#,
        person,
        first,
        &all,
        begins,
        MOST_LOOKED_AT
    )
    .fetch_all(db)
    .await
}
