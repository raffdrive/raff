//! Public links: whoever has one can look at a file or folder without an account.

use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

/// The link of a file or folder, for those who manage it.
#[derive(Debug)]
pub struct Link {
    pub id: Uuid,
    pub key_locked: Vec<u8>,
    pub password_hash: Option<String>,
    pub expires_at: Option<OffsetDateTime>,
    /// The name of who made it, or changed it last.
    pub created_by: String,
    /// How often somebody opened it, and when that was the last time.
    pub opened: i64,
    pub last_opened_at: Option<OffsetDateTime>,
}

/// Nothing if there is none, or if whoever made it may not share this any more.
pub async fn of(db: impl PgExecutor<'_>, item: Uuid) -> Result<Option<Link>> {
    query_as!(
        Link,
        "select l.id, l.key_locked, l.password_hash, l.expires_at, p.name as created_by,
           l.opened, l.last_opened_at
         from links l join people p on p.id = l.created_by
         where l.node_id = $1 and is_alive(l)",
        item
    )
    .fetch_optional(db)
    .await
}

/// The item with this key, also if it is in the bin.
pub async fn with_key(db: impl PgExecutor<'_>, key_hash: &[u8]) -> Result<Option<Uuid>> {
    query_scalar!("select node_id from links where key_hash = $1", key_hash)
        .fetch_optional(db)
        .await
}

/// Saves how the link of this item is now. Whoever changes it is responsible for it from now on.
/// With a new key, the old link does not work any more, and nobody opened the new one yet.
pub async fn save(
    db: impl PgExecutor<'_>,
    item: Uuid,
    link: &Link,
    key_hash: &[u8],
    person: Uuid,
) -> Result<()> {
    query!(
        "insert into links
           (node_id, id, key_hash, key_locked, password_hash, expires_at, created_by)
         values ($1, $2, $3, $4, $5, $6, $7)
         on conflict (node_id) do update set id = excluded.id, key_hash = excluded.key_hash,
           key_locked = excluded.key_locked, password_hash = excluded.password_hash,
           expires_at = excluded.expires_at, created_by = excluded.created_by,
           opened = case when links.id = excluded.id then links.opened else 0 end,
           last_opened_at = case when links.id = excluded.id then links.last_opened_at end",
        item,
        link.id,
        key_hash,
        link.key_locked,
        link.password_hash,
        link.expires_at,
        person
    )
    .execute(db)
    .await
    .map(drop)
}

/// False if there is none.
pub async fn remove(db: impl PgExecutor<'_>, item: Uuid) -> Result<bool> {
    let done = query!("delete from links where node_id = $1", item).execute(db).await?;
    Ok(done.rows_affected() == 1)
}

/// A link that works right now.
#[derive(Debug, Clone)]
pub struct Working {
    pub id: Uuid,
    /// What it opens.
    pub item: Uuid,
    pub password_hash: Option<String>,
    /// Who made it, and their name.
    pub person: Uuid,
    pub created_by: String,
}

/// Finds a link by its key, or by its ID.
pub async fn working(
    db: impl PgExecutor<'_>,
    key_hash: Option<&[u8]>,
    id: Option<Uuid>,
) -> Result<Option<Working>> {
    query_as!(
        Working,
        "select l.id, l.node_id as item, l.password_hash, p.id as person, p.name as created_by
         from links l join people p on p.id = l.created_by
         where (l.key_hash = $1 or l.id = $2) and (l.expires_at is null or l.expires_at > now())
           and is_alive(l)",
        key_hash,
        id
    )
    .fetch_optional(db)
    .await
}

/// Somebody opened it just now.
pub async fn opened(db: impl PgExecutor<'_>, id: Uuid) -> Result<()> {
    query!("update links set opened = opened + 1, last_opened_at = now() where id = $1", id)
        .execute(db)
        .await
        .map(drop)
}
