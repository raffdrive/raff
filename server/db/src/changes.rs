//! What changed, for open websites and phones.

use sqlx::{PgExecutor, Result, query};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Kind {
    /// New, or with a new version.
    Saved,
    /// In another folder or with another name.
    Moved,
    Trashed,
    Restored,
    /// Somebody else may open it now, or not any more.
    Shared,
}

/// In the same transaction as the change itself, so nobody can miss it.
pub async fn add(db: impl PgExecutor<'_>, drive: Uuid, nodes: &[Uuid], kind: Kind) -> Result<()> {
    query!(
        "insert into changes (drive_id, node_id, kind) select $1, id, $3 from unnest($2::uuid[]) id",
        drive,
        nodes,
        kind as _
    )
    .execute(db)
    .await
    .map(drop)
}
