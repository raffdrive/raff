//! Moves things into another drive, with everything in them. Their bytes stay where they are on the
//! disk.

use sqlx::{PgConnection, Result, query, query_scalar};
use uuid::Uuid;

use crate::cleaning::forget_contents;
use crate::saving::use_space;

#[derive(Debug, PartialEq, Eq)]
pub enum Moved {
    Yes,
    /// Something in it must never be deleted, so it has to stay.
    IsKept,
}

/// Needs [`crate::drives::lock`] for both drives. The parent of this file or folder is in the other
/// drive already.
pub async fn to_drive(db: &mut PgConnection, id: Uuid, from: Uuid, to: Uuid) -> Result<Moved> {
    let all = query_scalar!(
        r#"with recursive down as (
             select $1::uuid as id, 0 as level
             union all
             select n.id, level + 1 from down join nodes n on n.parent_id = down.id
             where n.trashed_at is null and level < 101
           )
           select id as "id!" from down"#,
        id
    );
    let all = all.fetch_all(&mut *db).await?;
    let is_kept = query_scalar!(
        r#"select exists (select from keeps where node_id = any($1)) as "is!""#,
        &all
    );
    if is_kept.fetch_one(&mut *db).await? {
        return Ok(Moved::IsKept);
    }
    // What was deleted before is not for the people of the other drive. It stays in the trash here.
    query!(
        "update nodes n set parent_id = top.id from nodes top
         where n.parent_id = any($1) and n.trashed_at is not null
           and top.drive_id = $2 and top.parent_id is null",
        &all,
        from
    )
    .execute(&mut *db)
    .await?;
    query!("update nodes set drive_id = $2 where id = any($1)", &all, to).execute(&mut *db).await?;
    query!("update uploads set drive_id = $2 where folder_id = any($1)", &all, to)
        .execute(&mut *db)
        .await?;
    move_contents(db, &all, from, to).await?;
    Ok(Moved::Yes)
}

/// Every drive has its own list of bytes. Two of them can say the same place on the disk.
async fn move_contents(db: &mut PgConnection, files: &[Uuid], from: Uuid, to: Uuid) -> Result<()> {
    // First the versions, then their bytes, like the cleaning. Otherwise two wait for each other.
    query!("select from versions where node_id = any($1) for update", files)
        .execute(&mut *db)
        .await?;
    let old = query!(
        "select distinct c.id, c.hash from versions v join contents c on c.id = v.content_id
         where v.node_id = any($1)",
        files
    );
    let old = old.fetch_all(&mut *db).await?;
    let (old, hashes): (Vec<_>, Vec<_>) = old.into_iter().map(|old| (old.id, old.hash)).unzip();
    // Until this transaction ends, nobody deletes or moves any of them, in both drives.
    query!(
        "select from contents where drive_id in ($1, $2) and hash = any($3)
         order by drive_id, hash for update",
        from,
        to,
        &hashes
    )
    .execute(&mut *db)
    .await?;
    let new = query_scalar!(
        "insert into contents
           (drive_id, hash, bytes, stored_file_id, position, scan, scanned_at)
         select $2, hash, bytes, stored_file_id, position, scan, scanned_at
         from contents where id = any($1)
         on conflict (drive_id, hash) do nothing
         returning bytes",
        &old,
        to
    );
    let new: i64 = new.fetch_all(&mut *db).await?.iter().sum();
    use_space(&mut *db, to, new).await?;
    query!(
        "update versions v set content_id = new.id
         from contents old join contents new on new.drive_id = $3 and new.hash = old.hash
         where v.content_id = old.id and old.id = any($1) and v.node_id = any($2)",
        &old,
        files,
        to
    )
    .execute(&mut *db)
    .await?;
    forget_contents(db, old).await
}
