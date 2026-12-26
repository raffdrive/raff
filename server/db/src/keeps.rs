//! What must never be deleted, for example because of a legal case. People can still put it into the
//! trash and then nobody sees it, but it stays.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Keep {
    pub id: Uuid,
    /// The file or folder, with everything in it. The top folder means a whole drive.
    pub item: Uuid,
    /// Empty for a whole drive.
    pub name: String,
    /// The name of the drive, or of whose drive it is.
    pub drive: String,
    pub reason: String,
    /// The name of who decided it.
    pub created_by: Option<String>,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
}

/// The newest first, at most 1000.
pub async fn list(db: impl PgExecutor<'_>) -> Result<Vec<Keep>> {
    query_as!(
        Keep,
        r#"select k.id, k.node_id as item, n.name, n.drive as "drive!", k.reason,
             (select name from people where id = k.created_by) as created_by, k.created_at
           from (select * from keeps order by id desc limit 1000) k cross join lateral (
             select n.name, coalesce(owner.name, d.name) as drive
             from nodes n join drives d on d.id = n.drive_id
             left join people owner on owner.id = d.person_id
             where n.id = k.node_id
             offset 0 -- keeps Postgres looking up one at a time
           ) n
           order by k.id desc"#
    )
    .fetch_all(db)
    .await
}

/// Nothing if this file or folder does not exist. In the trash it still does.
pub async fn add(
    db: impl PgExecutor<'_>,
    item: Uuid,
    reason: &str,
    person: Uuid,
) -> Result<Option<Uuid>> {
    query_scalar!(
        "insert into keeps (node_id, reason, created_by)
         select id, $2, $3 from nodes where id = $1 for key share
         returning id",
        item,
        reason,
        person
    )
    .fetch_optional(db)
    .await
}

/// Says which file or folder it was.
pub async fn remove(db: impl PgExecutor<'_>, id: Uuid) -> Result<Option<Uuid>> {
    query_scalar!("delete from keeps where id = $1 returning node_id", id).fetch_optional(db).await
}

/// Would this not be kept any more if it was in the other folder?
pub async fn is_lost(db: impl PgExecutor<'_>, from: Uuid, to: Uuid) -> Result<bool> {
    query_scalar!(
        r#"select exists (select kept_by($1) except select kept_by($2)) as "is!""#,
        from,
        to
    )
    .fetch_one(db)
    .await
}
