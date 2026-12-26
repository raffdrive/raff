//! What the virus scanner has not seen yet, and what it said.

use sqlx::{PgConnection, PgExecutor, Result, query, query_as};
use uuid::Uuid;

use crate::changes::{self, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Scan {
    Clean,
    Infected,
    NotScannable,
}

#[derive(Debug)]
pub struct Unscanned {
    pub id: i64,
    pub path: String,
    pub position: i64,
    pub bytes: i64,
}

/// The newest first: somebody is waiting for them right now. After the scanner was switched on, all
/// the others come after that. `before` is the last one of the part before.
pub async fn next(db: impl PgExecutor<'_>, before: i64, most: i64) -> Result<Vec<Unscanned>> {
    query_as!(
        Unscanned,
        "select c.id, s.path, c.position, c.bytes
         from contents c join stored_files s on s.id = c.stored_file_id
         where c.id = any(array(
           select id from contents where scan is null and id < $1 order by id desc limit $2
         ))
         order by c.id desc",
        before,
        most
    )
    .fetch_all(db)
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
