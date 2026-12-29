//! Files and folders. Whoever asks for one gets it only if they may open it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::Level;
use crate::looking::FileKind;
use crate::scanning::Scan;

/// Folders are at most this deep.
pub const DEEPEST: i64 = 100;

/// A file or folder, and what the person who asks may do with it.
#[derive(Debug, Clone)]
pub struct Node {
    pub id: Uuid,
    pub drive: Uuid,
    /// Nothing for the top folder of a drive.
    pub parent: Option<Uuid>,
    pub is_folder: bool,
    pub name: String,
    pub level: Level,
}

/// A line in a list of files, as the website and the app get it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: Uuid,
    pub is_folder: bool,
    pub name: String,
    pub bytes: i64,
    /// Of a file: when it was changed on the device it comes from.
    #[serde(with = "rfc3339")]
    pub changed_at: OffsetDateTime,
    /// The name of who changed it last.
    pub changed_by: Option<String>,
    /// What the virus scanner said. Nothing if it has not seen it.
    pub scan: Option<Scan>,
    /// So many people and groups can open it because of a line right here, and not above.
    pub shared_with: i64,
    /// It has a public link.
    pub has_link: bool,
    /// By the person who asks.
    pub is_starred: bool,
    /// The tags of the person who asks, by name.
    pub tags: Vec<Uuid>,
    /// Of a file: the newest one.
    pub version: Option<Uuid>,
    /// There is a picture of what is in it, for a list.
    pub has_small: bool,
    /// There is one for the whole screen, because the file itself is big or no browser shows it.
    pub has_large: bool,
    /// What it really is, if somebody looked inside already. Otherwise its name has to do.
    pub file_kind: Option<FileKind>,
}

/// One of the folders above.
#[derive(Debug, Serialize, ToSchema)]
pub struct Above {
    pub id: Uuid,
    /// Empty for the top folder of a drive.
    pub name: String,
}

/// The top folder of a drive.
pub async fn top(db: impl PgExecutor<'_>, drive: Uuid) -> Result<Option<Uuid>> {
    query_scalar!("select id from nodes where drive_id = $1 and parent_id is null", drive)
        .fetch_optional(db)
        .await
}

/// Nothing if this person may not open it, if it is in the trash, or if it does not exist. Nobody
/// learns which of the three.
pub async fn find(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<Option<Node>> {
    let node = query!(
        r#"select n.id, n.drive_id, n.parent_id, n.kind = 'folder' as "is_folder!", n.name,
             access_of($1, n.id) as level
           from nodes n where n.id = $2"#,
        person,
        id
    );
    Ok(node.fetch_optional(db).await?.and_then(|node| {
        Some(Node {
            id: node.id,
            drive: node.drive_id,
            parent: node.parent_id,
            is_folder: node.is_folder,
            name: node.name,
            level: node.level?.into(),
        })
    }))
}

/// This folder and all above it that this person may open, the highest first.
pub async fn way_to(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<Vec<Above>> {
    query_as!(
        Above,
        "select n.id, n.name from path_up($2) up join nodes n on n.id = up.id
         where access_of($1, n.id) is not null
         order by up.depth desc",
        person,
        id
    )
    .fetch_all(db)
    .await
}

/// The same for somebody with a link: only if it is this folder itself, or somewhere in it.
pub async fn find_inside(db: impl PgExecutor<'_>, folder: Uuid, id: Uuid) -> Result<Option<Node>> {
    let node = query!(
        r#"select n.id, n.drive_id, n.parent_id, n.kind = 'folder' as "is_folder!", n.name
           from nodes n
           where n.id = $2 and exists (select from path_up($2) up where up.id = $1)"#,
        folder,
        id
    );
    Ok(node.fetch_optional(db).await?.map(|node| Node {
        id: node.id,
        drive: node.drive_id,
        parent: node.parent_id,
        is_folder: node.is_folder,
        name: node.name,
        level: Level::View,
    }))
}

/// Those of them that are this folder itself, or somewhere in it.
pub async fn only_inside(db: impl PgExecutor<'_>, folder: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>> {
    query_scalar!(
        r#"select id as "id!" from unnest($2::uuid[]) id
           where exists (select from path_up(id) up where up.id = $1)"#,
        folder,
        ids
    )
    .fetch_all(db)
    .await
}

/// The way from one folder to another one somewhere in it, both included.
pub async fn way_inside(db: impl PgExecutor<'_>, folder: Uuid, id: Uuid) -> Result<Vec<Above>> {
    query_as!(
        Above,
        "select n.id, n.name from path_up($2) up join nodes n on n.id = up.id
         where up.depth <= (select depth from path_up($2) where id = $1)
         order by up.depth desc",
        folder,
        id
    )
    .fetch_all(db)
    .await
}

/// The last item of a part of the list: the next part comes after it, even if somebody renamed or
/// deleted it in between.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct After(bool, String, Uuid);

impl After {
    pub fn new(is_folder: bool, name: String, id: Uuid) -> Self {
        Self(!is_folder, name, id)
    }

    pub fn parts(&self) -> (bool, &str, Uuid) {
        (self.0, &self.1, self.2)
    }
}

impl From<&Item> for After {
    fn from(last: &Item) -> Self {
        Self::new(last.is_folder, last.name.clone(), last.id)
    }
}

/// What is in a folder: folders first, then files, both by name.
pub async fn list(
    db: impl PgExecutor<'_>,
    person: Uuid,
    folder: Uuid,
    after: &After,
    most: i64,
) -> Result<Vec<Item>> {
    query_as!(
        Item,
        r#"select i.id as "id!", i.kind = 'folder' as "is_folder!", i.name as "name!",
             i.bytes as "bytes!", i.changed_at as "changed_at!", i.changed_by, i.scan as "scan: Scan",
             i.shared_with as "shared_with!", i.has_link as "has_link!",
             exists (select from person_nodes p where p.person_id = $6 and p.node_id = i.id
               and p.starred_at is not null) as "is_starred!",
             tags_of($6, i.id) as "tags!",
             i.version_id as version, i.has_small as "has_small!", i.has_large as "has_large!",
             i.file_kind as "file_kind: FileKind"
           from items i
           where i.parent_id = $1
             and (i.kind = 'file', i.name collate by_name, i.id) > ($2, $3, $4)
           order by i.kind = 'file', i.name collate by_name, i.id
           limit $5"#,
        folder,
        after.0,
        after.1,
        after.2,
        most,
        person
    )
    .fetch_all(db)
    .await
}

/// Nothing if the folder has something with this name already.
pub async fn add_folder(
    db: impl PgExecutor<'_>,
    folder: &Node,
    name: &str,
    person: Uuid,
) -> Result<Option<Uuid>> {
    query_scalar!(
        "insert into nodes (drive_id, parent_id, kind, name, changed_by)
         values ($1, $2, 'folder', $3, $4)
         on conflict (parent_id, name) where trashed_at is null do nothing
         returning id",
        folder.drive,
        folder.id,
        name,
        person
    )
    .fetch_optional(db)
    .await
}

/// How many folders are above this one.
pub async fn depth(db: impl PgExecutor<'_>, id: Uuid) -> Result<i64> {
    query_scalar!(r#"select count(*) - 1 as "depth!" from path_up($1)"#, id).fetch_one(db).await
}

/// How many levels of folders are below this one, trash included.
pub async fn height(db: impl PgExecutor<'_>, id: Uuid) -> Result<i64> {
    query_scalar!(
        r#"with recursive down as (
             select $1::uuid as id, 0::bigint as level
             union all
             select n.id, level + 1 from down join nodes n on n.parent_id = down.id
             where n.kind = 'folder' and level < 100
           )
           select max(level) as "height!" from down"#,
        id
    )
    .fetch_one(db)
    .await
}

/// Is the first one the same as the second, or somewhere below it?
pub async fn is_inside(db: impl PgExecutor<'_>, inner: Uuid, outer: Uuid) -> Result<bool> {
    query_scalar!(r#"select exists (select from path_up($1) where id = $2) as "is!""#, inner, outer)
        .fetch_one(db)
        .await
}

/// Until this transaction ends, nobody else changes this file or folder itself.
pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<()> {
    query!("select from nodes where id = $1 for no key update", id).execute(db).await.map(drop)
}

/// Puts something into a folder of the same drive, with this name. False if the name is taken there.
pub async fn put(db: impl PgExecutor<'_>, id: Uuid, folder: Uuid, name: &str) -> Result<bool> {
    let done = query!(
        "update nodes set parent_id = $2, name = $3 where id = $1 and trashed_at is null",
        id,
        folder,
        name
    );
    match done.execute(db).await {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(false),
        done => done.map(|_| true),
    }
}

/// Where the bytes of a file are.
#[derive(Debug)]
pub struct Stored {
    /// Of the content.
    pub id: i64,
    /// In the folder of all files.
    pub path: String,
    pub position: i64,
    pub bytes: i64,
    pub hash: Vec<u8>,
    pub scan: Option<Scan>,
    /// This person uploaded it. That it is in their own drive is not enough: others can put
    /// something there.
    pub is_mine: bool,
}

/// The newest version, or the one that is asked for if its days are not over. Ask [`find`] first
/// whether this person may open it.
pub async fn content(
    db: impl PgExecutor<'_>,
    person: Uuid,
    id: Uuid,
    version: Option<Uuid>,
    days: i32,
) -> Result<Option<Stored>> {
    query_as!(
        Stored,
        r#"select c.id, s.path, c.position, c.bytes, c.hash, c.scan as "scan: Scan",
             v.created_by is not distinct from $3 as "is_mine!"
           from nodes n
           join versions v on v.id = coalesce($2, n.version_id) and v.node_id = n.id
             and (v.replaced_at is null or v.replaced_at > now() - make_interval(days => $4))
           join contents c on c.id = v.content_id
           join stored_files s on s.id = c.stored_file_id
           where n.id = $1"#,
        id,
        version,
        person,
        days
    )
    .fetch_optional(db)
    .await
}

/// Where the bytes of many files are, for whoever sends them all at once. As above, ask first
/// whether this person may open them.
pub async fn contents(
    db: impl PgExecutor<'_>,
    person: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Stored>> {
    let found = query!(
        r#"select n.id, c.id as content, s.path, c.position, c.bytes, c.hash,
             c.scan as "scan: Scan", v.created_by is not distinct from $2 as "is_mine!"
           from nodes n
           join versions v on v.id = n.version_id
           join contents c on c.id = v.content_id
           join stored_files s on s.id = c.stored_file_id
           where n.id = any($1)"#,
        ids,
        person
    );
    let found = found.fetch_all(db).await?.into_iter().map(|it| {
        let stored = Stored {
            id: it.content,
            path: it.path,
            position: it.position,
            bytes: it.bytes,
            hash: it.hash,
            scan: it.scan,
            is_mine: it.is_mine,
        };
        (it.id, stored)
    });
    Ok(found.collect())
}
