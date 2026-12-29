//! Which pictures and scans may have writing on them that nobody has read yet.

use sqlx::{PgExecutor, Result, query, query_scalar};
use uuid::Uuid;

use crate::cleaning::OnDisk;
use crate::settings;

const NAME: &str = "reading";

/// Does an admin want this? A new Raff does not do it.
pub async fn is_on(db: impl PgExecutor<'_>) -> Result<bool> {
    settings::get(db, NAME).await.map(Option::unwrap_or_default)
}

pub async fn turn(db: impl PgExecutor<'_>, is_on: bool) -> Result<()> {
    settings::set(db, NAME, is_on).await
}

/// The newest one, and its drive.
pub async fn next(db: impl PgExecutor<'_>) -> Result<Option<(Uuid, OnDisk)>> {
    let next = query!(
        "select c.drive_id, c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from contents c join stored_files s on s.id = c.stored_file_id
         where c.id = any(array(
           select id from contents where may_have_writing and looked = 'done' and not is_damaged
           order by id desc limit 1
         ))"
    );
    Ok(next.fetch_optional(db).await?.map(|it| {
        let (id, stored, path, hash) = (it.id, it.stored, it.path, it.hash);
        (it.drive_id, OnDisk { id, stored, path, hash, bytes: it.bytes, position: it.position })
    }))
}

/// So many are left. After a million, nobody counts any more.
pub async fn left(db: impl PgExecutor<'_>) -> Result<i64> {
    query_scalar!(
        r#"select count(*) as "count!" from (
             select from contents where may_have_writing and looked = 'done' and not is_damaged
             order by id limit 1000000
           ) waiting"#
    )
    .fetch_one(db)
    .await
}

/// It is still there, and nobody else has read it.
pub async fn is_waiting(db: impl PgExecutor<'_>, content: i64) -> Result<bool> {
    query_scalar!(
        r#"select exists (
             select from contents where id = $1 and may_have_writing and looked = 'done'
           ) as "is_waiting!""#,
        content
    )
    .fetch_one(db)
    .await
}

/// What somebody read in these bytes before. An empty text means that nothing is written there.
pub async fn written(db: impl PgExecutor<'_>, hash: &[u8]) -> Result<Option<String>> {
    query_scalar!("select text from writings where hash = $1", hash).fetch_optional(db).await
}

/// It is read. With words on it, Raff can also learn what it is about. Without a text, nobody was able
/// to read it.
pub async fn done(db: impl PgExecutor<'_>, content: i64, text: Option<&str>) -> Result<()> {
    query!(
        "with done as (
           update contents set may_have_writing = false,
             is_learned = is_learned and coalesce($2, '') = ''
           where id = $1 and looked = 'done' returning hash
         )
         insert into writings (hash, text) select hash, $2 from done where $2 is not null
         on conflict (hash) do update set text = excluded.text",
        content,
        text
    )
    .execute(db)
    .await
    .map(drop)
}
