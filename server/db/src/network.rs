//! Files as a network drive sees them: by their path, and with locks.

use sqlx::{PgExecutor, Result, query, query_as};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::files::{After, Node};

/// What a program wants to know about a file or folder.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: Uuid,
    pub is_folder: bool,
    pub name: String,
    pub bytes: i64,
    pub created_at: OffsetDateTime,
    pub changed_at: OffsetDateTime,
    /// Of a file: its newest version, and the fingerprint of that.
    pub version: Option<Uuid>,
    pub hash: Option<Vec<u8>>,
}

impl From<&Entry> for After {
    fn from(last: &Entry) -> Self {
        Self::new(last.is_folder, last.name.clone(), last.id)
    }
}

/// Follows the names from this folder down. Nothing if one of them is not there, or if this person
/// may not open it.
pub async fn find(
    db: impl PgExecutor<'_>,
    person: Uuid,
    from: Uuid,
    names: &[String],
) -> Result<Option<(Node, Entry)>> {
    let found = query!(
        r#"with recursive way as (
             select $2::uuid as id, 0 as depth
             union all
             select n.id, depth + 1
             from way join nodes n on n.parent_id = way.id
               and n.name collate "C" = ($3::text[])[depth + 1] and n.trashed_at is null
             where depth < cardinality($3::text[])
           )
           select n.id, n.drive_id, n.parent_id, n.kind = 'folder' as "is_folder!", n.name, n.bytes,
             n.created_at, n.changed_at, n.version_id, c.hash as "hash?", access_of($1, n.id) as level
           from way join nodes n on n.id = way.id
           left join versions v on v.id = n.version_id
           left join contents c on c.id = v.content_id
           where depth = cardinality($3::text[])"#,
        person,
        from,
        names
    );
    Ok(found.fetch_optional(db).await?.and_then(|it| {
        let node = Node {
            id: it.id,
            drive: it.drive_id,
            parent: it.parent_id,
            is_folder: it.is_folder,
            name: it.name.clone(),
            level: it.level?.into(),
        };
        let entry = Entry {
            id: it.id,
            is_folder: it.is_folder,
            name: it.name,
            bytes: it.bytes,
            created_at: it.created_at,
            changed_at: it.changed_at,
            version: it.version_id,
            hash: it.hash,
        };
        Some((node, entry))
    }))
}

/// What is in a folder, in the same order as everywhere.
pub async fn list(
    db: impl PgExecutor<'_>,
    folder: Uuid,
    after: &After,
    most: i64,
) -> Result<Vec<Entry>> {
    let (is_file, name, id) = after.parts();
    query_as!(
        Entry,
        r#"select n.id, n.kind = 'folder' as "is_folder!", n.name, n.bytes, n.created_at,
             n.changed_at, n.version_id as version, c.hash as "hash?"
           from nodes n
           left join versions v on v.id = n.version_id
           left join contents c on c.id = v.content_id
           where n.parent_id = $1 and n.trashed_at is null
             and (n.kind = 'file', n.name collate by_name, n.id) > ($2, $3, $4)
           order by n.kind = 'file', n.name collate by_name, n.id
           limit $5"#,
        folder,
        is_file,
        name,
        id,
        most
    )
    .fetch_all(db)
    .await
}

/// These ones, if they are still there. Ask first whether this person may open them.
pub async fn some(db: impl PgExecutor<'_>, ids: &[Uuid]) -> Result<Vec<Entry>> {
    query_as!(
        Entry,
        r#"select n.id, n.kind = 'folder' as "is_folder!", n.name, n.bytes, n.created_at,
             n.changed_at, n.version_id as version, c.hash as "hash?"
           from nodes n
           left join versions v on v.id = n.version_id
           left join contents c on c.id = v.content_id
           where n.id = any($1) and n.trashed_at is null
           order by n.created_at, n.id"#,
        ids
    )
    .fetch_all(db)
    .await
}

/// Says when the newest version was changed on the device it comes from.
pub async fn changed_at(db: impl PgExecutor<'_>, id: Uuid, at: OffsetDateTime) -> Result<()> {
    query!(
        "with version as (
           update versions set changed_at = $2 where id = (select version_id from nodes where id = $1)
         )
         update nodes set changed_at = $2 where id = $1",
        id,
        at
    )
    .execute(db)
    .await
    .map(drop)
}

/// A program that is changing something.
#[derive(Debug, Clone)]
pub struct Lock {
    pub id: Uuid,
    pub node: Uuid,
    pub person: Uuid,
    pub owner: String,
    pub is_shared: bool,
    pub is_deep: bool,
    pub ends_at: OffsetDateTime,
    /// So many levels above the thing that was asked for.
    pub above: i32,
}

/// Is anything locked at all? Most of the time nothing is, and then nobody has to look further.
pub async fn any_lock(db: impl PgExecutor<'_>) -> Result<bool> {
    let lock = query!("select id from locks where ends_at > now() order by ends_at limit 1");
    Ok(lock.fetch_optional(db).await?.is_some())
}

/// The locks that count for this file or folder: its own, and those of folders above it that count
/// for everything in them.
pub async fn locks_on(db: impl PgExecutor<'_>, id: Uuid) -> Result<Vec<Lock>> {
    query_as!(
        Lock,
        r#"select l.id, l.node_id as node, l.person_id as person, l.owner, l.is_shared, l.is_deep,
             l.ends_at, up.depth as "above!"
           from path_up($1) up
           cross join lateral (select * from locks where node_id = up.id offset 0) l
           where (up.depth = 0 or l.is_deep) and l.ends_at > now()
           order by l.id"#,
        id
    )
    .fetch_all(db)
    .await
}

/// The locks of everything in this folder.
pub async fn locks_in(db: impl PgExecutor<'_>, folder: Uuid) -> Result<Vec<Lock>> {
    query_as!(
        Lock,
        r#"select l.id, l.node_id as node, l.person_id as person, l.owner, l.is_shared, l.is_deep,
             l.ends_at, 0 as "above!"
           from locks l
           where l.ends_at > now() and l.node_id <> $1
             and exists (select from path_up(l.node_id) up where up.id = $1)
           order by l.id"#,
        folder
    )
    .fetch_all(db)
    .await
}

/// Until this transaction ends, nobody else locks anything in this drive. So of two programs that
/// want the same file at the same moment, one gets it.
pub async fn one_by_one(db: impl PgExecutor<'_>, drive: Uuid) -> Result<()> {
    query!("select pg_advisory_xact_lock(hashtextextended($1::uuid::text, 2))", drive)
        .execute(db)
        .await
        .map(drop)
}

pub async fn lock(
    db: impl PgExecutor<'_>,
    node: Uuid,
    person: Uuid,
    owner: &str,
    (is_shared, is_deep): (bool, bool),
    seconds: f64,
) -> Result<Lock> {
    query_as!(
        Lock,
        r#"insert into locks (node_id, person_id, owner, is_shared, is_deep, ends_at)
           values ($1, $2, $3, $4, $5, now() + make_interval(secs => $6))
           returning id, node_id as node, person_id as person, owner, is_shared, is_deep, ends_at,
             0 as "above!""#,
        node,
        person,
        owner,
        is_shared,
        is_deep,
        seconds
    )
    .fetch_one(db)
    .await
}

/// It is still needed. Nothing if it is over already.
pub async fn renew_lock(
    db: impl PgExecutor<'_>,
    id: Uuid,
    person: Uuid,
    seconds: f64,
) -> Result<Option<Lock>> {
    query_as!(
        Lock,
        r#"update locks set ends_at = now() + make_interval(secs => $3)
           where id = $1 and person_id = $2 and ends_at > now()
           returning id, node_id as node, person_id as person, owner, is_shared, is_deep, ends_at,
             0 as "above!""#,
        id,
        person,
        seconds
    )
    .fetch_optional(db)
    .await
}

/// Only the person who locked it can do that. False if there is no such lock.
pub async fn unlock(db: impl PgExecutor<'_>, id: Uuid, person: Uuid) -> Result<bool> {
    let done = query!("delete from locks where id = $1 and person_id = $2", id, person);
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// Whatever was locked here is somewhere else now, or gone.
pub async fn unlock_all(db: impl PgExecutor<'_>, node: Uuid) -> Result<()> {
    query!("delete from locks where node_id = $1", node).execute(db).await.map(drop)
}

/// Those of programs that crashed.
pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from locks where ends_at < now()").execute(db).await.map(drop)
}
