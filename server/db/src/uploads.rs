//! Big uploads that are still running, or can be continued. What the database says about how much
//! is there counts, not how long the file on the disk is.

use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::files::Node;
use crate::saving::{Arriving, IfExists};

#[derive(Debug)]
pub struct New {
    /// Below the folder, such as "Trip/Day 1/boat.mp4".
    pub path: String,
    pub changed_at: Option<OffsetDateTime>,
    pub if_exists: IfExists,
    pub bytes: i64,
}

#[derive(Debug)]
pub struct Upload {
    pub id: Uuid,
    pub folder: Uuid,
    pub path: String,
    pub changed_at: Option<OffsetDateTime>,
    pub if_exists: IfExists,
    pub bytes_total: i64,
    /// So many bytes are really on the disk.
    pub bytes_here: i64,
    /// To go on with the fingerprint.
    pub hash_state: Vec<u8>,
    /// The file on the disk. Nothing when it is done.
    pub stored_id: Option<i64>,
    pub stored_path: Option<String>,
    /// The file it became. Nothing if it was skipped.
    pub file: Option<Uuid>,
}

impl Upload {
    pub fn arriving(&self) -> Option<Arriving> {
        Some(Arriving { id: self.stored_id?, path: self.stored_path.clone()? })
    }
}

pub async fn add(
    db: impl PgExecutor<'_>,
    person: Uuid,
    folder: &Node,
    arriving: &Arriving,
    new: &New,
) -> Result<Uuid> {
    query_scalar!(
        "insert into uploads
           (person_id, drive_id, folder_id, stored_file_id, path, changed_at, if_exists, bytes_total)
         values ($1, $2, $3, $4, $5, $6, $7, $8) returning id",
        person,
        folder.drive,
        folder.id,
        arriving.id,
        new.path,
        new.changed_at,
        new.if_exists as _,
        new.bytes
    )
    .fetch_one(db)
    .await
}

/// Everybody sees only their own. Whoever asks wants to go on with it, so its week starts again.
pub async fn find(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<Option<Upload>> {
    query_as!(
        Upload,
        r#"with u as (
             update uploads set used_at = now() where id = $1 and person_id = $2 returning *
           )
           select u.id, folder_id as folder, u.path, changed_at,
             if_exists as "if_exists: IfExists", bytes_total, bytes_here, hash_state,
             stored_file_id as stored_id, s.path as "stored_path?", node_id as file
           from u left join stored_files s on s.id = stored_file_id"#,
        id,
        person
    )
    .fetch_optional(db)
    .await
}

/// Where the file is that an upload became, with the folders on the way. Nothing if it is not in
/// this folder any more, or was replaced since.
pub async fn became(
    db: impl PgExecutor<'_>,
    upload: &Upload,
    file: Uuid,
) -> Result<Option<Vec<String>>> {
    query_scalar!(
        "select array_agg(above.name order by up.depth desc)
         from nodes n cross join path_up(n.id) up join nodes above on above.id = up.id
         where n.id = $1 and n.bytes = $2 and n.changed_at = coalesce($3, n.changed_at)
           and up.depth < (select depth from path_up($1) where id = $4)",
        file,
        upload.bytes_total,
        upload.changed_at,
        upload.folder
    )
    .fetch_one(db)
    .await
}

/// The disk has confirmed so many bytes.
pub async fn reached(
    db: impl PgExecutor<'_>,
    id: Uuid,
    bytes: i64,
    hash_state: &[u8],
) -> Result<()> {
    query!(
        "update uploads set bytes_here = $2, hash_state = $3, used_at = now() where id = $1",
        id,
        bytes,
        hash_state
    )
    .execute(db)
    .await
    .map(drop)
}

/// It is a file now. In the same transaction as the file itself: only then all bytes count as here.
pub async fn done(db: impl PgExecutor<'_>, id: Uuid, file: Option<Uuid>) -> Result<()> {
    query!(
        "update uploads set bytes_here = bytes_total, node_id = $2, stored_file_id = null,
           hash_state = '', used_at = now()
         where id = $1",
        id,
        file
    )
    .execute(db)
    .await
    .map(drop)
}

/// The upload is cancelled. True if there was one.
pub async fn remove(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<bool> {
    let done = query!("delete from uploads where id = $1 and person_id = $2", id, person);
    Ok(done.execute(db).await?.rows_affected() == 1)
}
