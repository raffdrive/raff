//! What the virus scanner has not seen yet, and what it said.

use serde::Serialize;
use sqlx::{PgConnection, PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::changes::{self, Kind};
use crate::cleaning::OnDisk;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Scan {
    Clean,
    /// Nobody can open it.
    Infected,
    /// It is locked or too big for the scanner. It opens, with a warning.
    NotScannable,
}

/// The newest ones: somebody is waiting for them right now. After the scanner was switched on, all
/// the others come after that.
pub async fn next(db: impl PgExecutor<'_>, most: i64) -> Result<Vec<OnDisk>> {
    query_as!(
        OnDisk,
        "select c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from contents c join stored_files s on s.id = c.stored_file_id
         where c.id = any(array(
           select id from contents where scan is null and not is_damaged order by id desc limit $1
         ))
         order by c.id desc",
        most
    )
    .fetch_all(db)
    .await
}

/// So many are waiting for the scanner. After a million, nobody counts any more.
pub async fn left(db: impl PgExecutor<'_>) -> Result<i64> {
    query_scalar!(
        r#"select count(*) as "count!" from (
             select from contents where scan is null and not is_damaged
             order by id limit 1000000
           ) waiting"#
    )
    .fetch_one(db)
    .await
}

/// Writes down what the scanner said, and tells everybody who has the file open. Gives back which
/// files have these bytes now, with their drive.
pub async fn done(db: &mut PgConnection, content: i64, scan: Scan) -> Result<Vec<(Uuid, Uuid)>> {
    query!("update contents set scan = $2, scanned_at = now() where id = $1", content, scan as _)
        .execute(&mut *db)
        .await?;
    let nodes = query!(
        "select n.drive_id, n.id from versions v join nodes n on n.version_id = v.id
         where v.content_id = $1",
        content
    );
    let nodes = nodes.fetch_all(&mut *db).await?;
    let nodes: Vec<_> = nodes.into_iter().map(|node| (node.drive_id, node.id)).collect();
    for (drive, node) in &nodes {
        changes::add(&mut *db, *drive, &[*node], Kind::Saved).await?;
    }
    Ok(nodes)
}
