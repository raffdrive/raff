//! Lists that are not a folder: what others share with me, what I starred or opened last, and what
//! a search finds.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::Level;
use crate::files::{Above, Item};
use crate::looking::FileKind;
use crate::people::as_typed;
use crate::scanning::Scan;

/// A file or folder outside of its folder.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    #[serde(flatten)]
    pub item: Item,
    pub drive: Uuid,
    pub level: Level,
    /// The folder it is in. Nothing if this person may not open that one.
    pub folder: Option<Above>,
    /// The name of who shared exactly this with me.
    pub shared_by: Option<String>,
    /// When I opened it last.
    #[serde(with = "rfc3339::option")]
    pub opened_at: Option<OffsetDateTime>,
    /// The public link that I made for it.
    pub link: Option<MyLink>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MyLink {
    pub has_password: bool,
    #[serde(with = "rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    /// How often somebody opened it.
    pub opened: i64,
}

/// These files and folders, each once and in the same order. What this person may not open is left
/// out, so whoever collects the IDs cannot give away too much.
pub async fn some(db: impl PgExecutor<'_>, person: Uuid, ids: &[Uuid]) -> Result<Vec<Found>> {
    let found = query!(
        r#"select i.id as "id!", i.kind = 'folder' as "is_folder!", i.name as "name!",
             i.bytes as "bytes!", i.changed_at as "changed_at!", i.changed_by, i.scan as "scan: Scan",
             i.shared_with as "shared_with!", i.has_link as "has_link!",
             mine.starred_at is not null as "is_starred!", mine.opened_at as "opened_at?",
             i.drive_id as "drive!", access.level as "level!", up.id as "folder?", up.name as "folder_name?",
             (select p.name from access a join people p on p.id = a.created_by
              where a.node_id = i.id and a.level < 40 and p.id <> $1 and (a.person_id = $1 or
                exists (select from group_members m where m.person_id = $1 and m.group_id = a.group_id))
              order by a.created_at desc limit 1) as shared_by,
             l.password_hash is not null as "has_password!", l.expires_at as "expires_at?", l.opened as "opened?",
             l.id is not null as "is_mine!", i.version_id as version, i.has_small as "has_small!",
             tags_of($1, i.id) as "tags!", i.has_large as "has_large!", i.file_kind as "file_kind: FileKind"
           from (select id, min(at) as at from unnest($2::uuid[]) with ordinality a (id, at)
                 group by id) asked
           join items i on i.id = asked.id
           left join person_nodes mine on mine.person_id = $1 and mine.node_id = i.id
           left join links l on l.node_id = i.id and l.created_by = $1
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
            tags: it.tags,
            version: it.version,
            has_small: it.has_small,
            has_large: it.has_large,
            file_kind: it.file_kind,
        },
        drive: it.drive,
        level: it.level.into(),
        folder: it.folder.zip(it.folder_name).map(|(id, name)| Above { id, name }),
        shared_by: it.shared_by,
        opened_at: it.opened_at,
        link: it.is_mine.then_some(MyLink {
            has_password: it.has_password,
            expires_at: it.expires_at,
            opened: it.opened.unwrap_or(0),
        }),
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

/// Everything this person made a public link for, the newest first. Also those that are over, so
/// they can be made longer.
pub async fn linked(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select node_id from links l where created_by = $1 and is_alive(l)
         order by created_at desc limit 1000",
        person
    )
    .fetch_all(db)
    .await
}

pub async fn star(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<()> {
    query!(
        "insert into person_nodes as p (person_id, node_id, starred_at) values ($1, $2, now())
         on conflict (person_id, node_id)
           do update set starred_at = coalesce(p.starred_at, now())",
        person,
        id
    )
    .execute(db)
    .await
    .map(drop)
}

pub async fn unstar(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<()> {
    query!(
        "update person_nodes set starred_at = null where person_id = $1 and node_id = $2",
        person,
        id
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

/// So many of the names that fit are looked at in every drive, and so many files below what was
/// shared with this person. In a huge drive the few they may open could be missing in the first.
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
        r#"with recursive mine as (
             select node_id from access where person_id = $1
             union all
             select a.node_id from group_members m join access a using (group_id)
             where m.person_id = $1
           ), below as (
             select n.id, n.name, n.changed_at from mine join nodes n on n.id = mine.node_id
             where n.parent_id is not null and n.trashed_at is null
             union
             select n.* from below cross join lateral (
               select id, name, changed_at from nodes
               where parent_id = below.id and trashed_at is null offset 0
             ) n
           ), near as materialized (select * from below limit $5), found as (
             select id, name ilike $4 as begins, changed_at from near
             where name ilike $2 and name ilike all ($3)
             union
             select n.id, n.name ilike $4 as begins, n.changed_at
             from (select distinct drive_id from mine join nodes n on n.id = mine.node_id) d
             cross join lateral (
               select id, name, changed_at from nodes n
               where n.drive_id = d.drive_id and n.name ilike $2 and n.name ilike all ($3)
                 and n.trashed_at is null and n.parent_id is not null
               limit $5
             ) n
           )
           -- "offset 0": first sorted, then checked, and only until there are 100.
           select id as "id!" from (
             select * from found order by begins desc, changed_at desc, id offset 0
           ) best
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

/// The files with these contents that this person may open, in the same order, each with its key. A
/// key is what the search calls a content: "drive-hash".
pub async fn with_contents(
    db: impl PgExecutor<'_>,
    person: Uuid,
    keys: &[String],
    most: usize,
) -> Result<Vec<(Uuid, String)>> {
    let found = query!(
        r#"select id as "id!", key as "key!" from (
             select n.id, asked.key
             from unnest($2::text[]) with ordinality asked (key, at)
             join contents c on c.drive_id = left(asked.key, 36)::uuid
               and c.hash = decode(substr(asked.key, 38), 'hex')
             join versions v on v.content_id = c.id
             join nodes n on n.version_id = v.id
             where n.trashed_at is null
             order by asked.at, n.changed_at desc, n.id offset 0
           ) best
           where access_of($1, id) is not null
           limit $3"#,
        person,
        keys,
        i64::try_from(most).unwrap_or(i64::MAX)
    );
    Ok(found.fetch_all(db).await?.into_iter().map(|it| (it.id, it.key)).collect())
}
