//! The trash: things stay there for some days, and then they are gone. Only the thing itself is
//! marked, not everything inside.

use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, Result, query, query_as};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::Level;
use crate::looking::FileKind;

/// A line in the list of the trash.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    pub id: Uuid,
    pub is_folder: bool,
    pub name: String,
    pub bytes: i64,
    #[serde(with = "rfc3339")]
    pub trashed_at: OffsetDateTime,
    /// The name of who did it.
    pub trashed_by: Option<String>,
    /// The name of the folder it was in. Empty for the top folder of a drive.
    pub folder: Option<String>,
    /// What it really is, as in every other list.
    pub file_kind: Option<FileKind>,
}

/// Something in the trash, and where it can go back to.
#[derive(Debug)]
pub struct Trashed {
    pub id: Uuid,
    pub drive: Uuid,
    pub is_folder: bool,
    pub name: String,
    /// Where it was.
    pub folder: Uuid,
    /// What this person may do in that folder. Nothing if it is in the trash too.
    pub level: Option<Level>,
    pub top: Uuid,
    /// What this person may do in the top folder of the drive.
    pub level_top: Option<Level>,
}

/// Puts something into the trash. False if it is there already.
pub async fn add(db: impl PgExecutor<'_>, id: Uuid, person: Uuid) -> Result<bool> {
    let done = query!(
        "update nodes set trashed_at = now(), trashed_by = $2
         where id = $1 and trashed_at is null and parent_id is not null",
        id,
        person
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// The last item of a part of the list: the next part comes after it.
#[derive(Debug, Serialize, Deserialize)]
pub struct After(#[serde(with = "rfc3339")] OffsetDateTime, Uuid);

impl From<&TrashItem> for After {
    fn from(last: &TrashItem) -> Self {
        Self(last.trashed_at, last.id)
    }
}

/// What is in the trash of a drive, the newest first.
pub async fn list(
    db: impl PgExecutor<'_>,
    drive: Uuid,
    days: i32,
    after: Option<&After>,
    most: i64,
) -> Result<Vec<TrashItem>> {
    query_as!(
        TrashItem,
        r#"select n.id, n.kind = 'folder' as "is_folder!", n.name, n.bytes,
             n.trashed_at as "trashed_at!", p.name as "trashed_by?", up.name as "folder?",
             (select c.file_kind from versions v join contents c on c.id = v.content_id
              where v.id = n.version_id) as "file_kind: FileKind"
           from nodes n
           left join people p on p.id = n.trashed_by
           left join nodes up on up.id = n.parent_id
           where n.drive_id = $1 and n.trashed_at > now() - make_interval(days => $2)
             and (n.trashed_at, n.id) < (coalesce($3, timestamptz 'infinity'),
               coalesce($4, uuid 'ffffffff-ffff-ffff-ffff-ffffffffffff'))
           order by n.trashed_at desc, n.id desc
           limit $5"#,
        drive,
        days,
        after.map(|after| after.0),
        after.map(|after| after.1),
        most
    )
    .fetch_all(db)
    .await
}

/// Nothing if it is not in the trash, or if its days are over. Until this transaction ends, nobody
/// else changes it.
pub async fn find(
    db: impl PgExecutor<'_>,
    person: Uuid,
    id: Uuid,
    days: i32,
) -> Result<Option<Trashed>> {
    let node = query!(
        r#"select n.id, n.drive_id, n.kind = 'folder' as "is_folder!", n.name, n.parent_id as "folder!",
             access_of($1, n.parent_id) as level, top.id as top, access_of($1, top.id) as level_top
           from nodes n join nodes top on top.drive_id = n.drive_id and top.parent_id is null
           where n.id = $2 and n.trashed_at > now() - make_interval(days => $3)
           for no key update of n"#,
        person,
        id,
        days
    );
    Ok(node.fetch_optional(db).await?.map(|node| Trashed {
        id: node.id,
        drive: node.drive_id,
        is_folder: node.is_folder,
        name: node.name,
        folder: node.folder,
        level: node.level.map(Into::into),
        top: node.top,
        level_top: node.level_top.map(Into::into),
    }))
}

/// Takes it out again, into this folder and with this name. False if the name is taken there.
pub async fn take_back(
    db: impl PgExecutor<'_>,
    id: Uuid,
    folder: Uuid,
    name: &str,
) -> Result<bool> {
    let done = query!(
        "update nodes set trashed_at = null, trashed_by = null, parent_id = $2, name = $3
         where id = $1",
        id,
        folder,
        name
    );
    match done.execute(db).await {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(false),
        done => done.map(|_| true),
    }
}

/// Its days are over right now. Nobody sees it any more, and soon it is deleted.
pub async fn end(db: impl PgExecutor<'_>, id: Uuid) -> Result<()> {
    query!("update nodes set trashed_at = '-infinity' where id = $1", id)
        .execute(db)
        .await
        .map(drop)
}

/// The same for everything in the trash of a drive.
pub async fn end_all(db: impl PgExecutor<'_>, drive: Uuid) -> Result<()> {
    query!(
        "update nodes set trashed_at = '-infinity'
         where drive_id = $1 and trashed_at > '-infinity'",
        drive
    )
    .execute(db)
    .await
    .map(drop)
}
