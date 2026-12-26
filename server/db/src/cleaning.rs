//! What is really deleted, and when. Nothing here can hurry: the days are always counted by the
//! database, and every step looks again, in the same transaction, whether anybody still needs it.
//!
//! A file goes in this order: out of the trash, then its versions, then their bytes if nobody else
//! has the same ones, then the file on the disk, a week later.

use std::collections::BTreeMap;

use sqlx::{PgConnection, PgExecutor, Result, query, query_as, query_scalar};
use uuid::Uuid;

use crate::saving::{Arriving, use_space};

/// So many at once, so that nobody waits long for the locks.
const SOME: i64 = 1000;

/// Drives with something in the trash whose days are over.
pub async fn drives(db: impl PgExecutor<'_>, days: i32) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select distinct drive_id from nodes
         where trashed_at is not null and trashed_at <= now() - make_interval(days => $1)",
        days
    )
    .fetch_all(db)
    .await
}

/// Deletes some of what is too old in the trash of a drive. Call it again until it says false.
/// Needs [`crate::drives::lock`]: nobody may take something back right now.
///
/// A folder goes from the outside in: first everything in it counts as deleted too, and then
/// whatever has nothing inside any more really goes. So something that must be kept stays, together
/// with the folders it is in.
pub async fn empty_trash(db: &mut PgConnection, drive: Uuid, days: i32) -> Result<bool> {
    let inside = query!(
        "update nodes set trashed_at = '-infinity'
         where id = any(array(
           select n.id from nodes up join nodes n on n.parent_id = up.id and n.trashed_at is null
           where up.drive_id = $1 and up.trashed_at is not null
             and up.trashed_at <= now() - make_interval(days => $2)
           limit $3
         ))",
        drive,
        days,
        SOME
    );
    let inside = inside.execute(&mut *db).await?.rows_affected();
    // This one was deleted before its folder, but its own days are not over yet.
    query!(
        "update nodes n set parent_id = top.id
         from nodes up, nodes top
         where up.drive_id = $1 and up.trashed_at is not null
           and up.trashed_at <= now() - make_interval(days => $2)
           and n.parent_id = up.id and n.trashed_at > now() - make_interval(days => $2)
           and top.drive_id = $1 and top.parent_id is null
           and not is_kept(up.id)",
        drive,
        days
    )
    .execute(&mut *db)
    .await?;
    let gone = query_scalar!(
        "select n.id from nodes n
         where n.drive_id = $1 and n.trashed_at is not null
           and n.trashed_at <= now() - make_interval(days => $2)
           and not exists (select from nodes inside where inside.parent_id = n.id)
           and not is_kept(n.id)
         limit $3",
        drive,
        days,
        SOME
    );
    let gone = gone.fetch_all(&mut *db).await?;
    let contents =
        query_scalar!("delete from versions where node_id = any($1) returning content_id", &gone);
    let contents = contents.fetch_all(&mut *db).await?;
    query!("delete from nodes where id = any($1)", &gone).execute(&mut *db).await?;
    forget_contents(db, contents).await?;
    Ok(inside > 0 || !gone.is_empty())
}

/// Deletes some versions that were replaced long ago. Call it again until it says false.
pub async fn old_versions(db: &mut PgConnection, days: i32) -> Result<bool> {
    let contents = query_scalar!(
        "delete from versions where id = any(array(
           select id from versions
           where replaced_at <= now() - make_interval(days => $1) and not is_kept(node_id)
           limit $2
           for update skip locked -- somebody is using it right now, so another time
         ))
         returning content_id",
        days,
        SOME
    );
    let contents = contents.fetch_all(&mut *db).await?;
    let some = !contents.is_empty();
    forget_contents(db, contents).await?;
    Ok(some)
}

/// Some versions are gone. Which bytes does nobody need any more?
pub(crate) async fn forget_contents(db: &mut PgConnection, contents: Vec<i64>) -> Result<()> {
    // Somebody may be saving the same bytes right now. This waits for them, and the next statement
    // sees what they did. Whoever comes after this waits too, and then saves the bytes again.
    query!("select from contents where id = any($1) order by drive_id, hash for update", &contents)
        .execute(&mut *db)
        .await?;
    let gone = query!(
        "delete from contents c
         where id = any($1) and not exists (select from versions v where v.content_id = c.id)
         returning drive_id, bytes, stored_file_id",
        &contents
    );
    let gone = gone.fetch_all(&mut *db).await?;
    let mut space = BTreeMap::<_, i64>::new();
    for content in &gone {
        *space.entry(content.drive_id).or_default() -= content.bytes;
    }
    for (drive, bytes) in space {
        use_space(&mut *db, drive, bytes).await?;
    }
    let stored: Vec<_> = gone.iter().map(|content| content.stored_file_id).collect();
    forget_stored(db, &stored).await
}

/// Some bytes in these files on the disk are not needed any more. Are any others?
async fn forget_stored(db: &mut PgConnection, stored: &[i64]) -> Result<()> {
    // One after the other. Otherwise two could each think that the other one still needs it.
    query!("select from stored_files where id = any($1) order by id for update", stored)
        .execute(&mut *db)
        .await?;
    count_needed(db, stored).await
}

/// How much of these files on the disk does anybody need? In a tar every file needs 512 bytes for
/// its name, and is filled up to a multiple of 512. At the end there are 1024 more.
pub(crate) async fn count_needed(db: impl PgExecutor<'_>, stored: &[i64]) -> Result<()> {
    query!(
        "update stored_files s
         set removed_at = case when needed is null then now() end,
           has_holes = coalesce(needed < s.bytes * 0.7, false)
         from (
           select s.id, 1024 + sum(512 + (c.bytes + 511) / 512 * 512) as needed
           from stored_files s left join contents c on c.stored_file_id = s.id
           where s.id = any($1) group by s.id
         ) rest
         where s.id = rest.id and s.removed_at is null",
        stored
    )
    .execute(db)
    .await
    .map(drop)
}

/// Uploads that nobody goes on with.
pub async fn old_uploads(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from uploads where used_at < now() - interval '7 days'")
        .execute(db)
        .await
        .map(drop)
}

/// The next file that can leave the disk: nobody needed it for a week, or it never became anything.
/// The week is for backups: whoever copies the database first and the disk after that has
/// everything, even if the copy takes days. Delete it from the disk before this transaction ends.
/// `skip` are those that the disk did not want to delete.
pub async fn next_to_remove(
    db: impl PgExecutor<'_>,
    skip: &[i64],
) -> Result<Option<(i64, String)>> {
    query!(
        "delete from stored_files where id = (
           (select id from stored_files
            where removed_at <= now() - interval '7 days' and id <> all($1) limit 1)
           union all
           (select id from stored_files s where saved_at is null
              and created_at < now() - interval '1 day' and id <> all($1)
              and not exists (select from uploads u where u.stored_file_id = s.id)
            limit 1)
           limit 1
         )
         returning id, path",
        skip
    )
    .map(|file| (file.id, file.path))
    .fetch_optional(db)
    .await
}

/// Bytes on the disk that move to another file.
#[derive(Debug)]
pub struct Moving {
    pub id: i64,
    pub stored: i64,
    pub path: String,
    pub hash: Vec<u8>,
    pub bytes: i64,
    pub position: i64,
}

/// What is left in a file that is mostly not needed any more.
pub async fn next_with_holes(db: impl PgExecutor<'_>) -> Result<Vec<Moving>> {
    query_as!(
        Moving,
        "select c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from contents c join stored_files s on s.id = c.stored_file_id
         where s.id = (
           select id from stored_files where has_holes and removed_at is null and not is_damaged
           limit 1
         )
         order by c.position"
    )
    .fetch_all(db)
    .await
}

/// Many small files on the disk that are better off as one. Nothing if there are only a few.
pub async fn next_small(db: impl PgExecutor<'_>) -> Result<Vec<Moving>> {
    let small = query_as!(
        Moving,
        "with small as (
           select id, path from stored_files
           where bytes < 1048576 and removed_at is null and not is_damaged and saved_at < now() - interval '1 hour'
           order by saved_at limit 100
         )
         select c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from small s join contents c on c.stored_file_id = s.id
         where (select count(*) from small) = 100
         order by c.stored_file_id, c.position"
    );
    small.fetch_all(db).await
}

/// The bytes are in a new file now, and the disk has confirmed it. `moved` says where in it each
/// one is. False if nobody needs any of them any more: then the new file is not needed either.
pub async fn moved(
    db: &mut PgConnection,
    old: &[i64],
    new: &Arriving,
    bytes: i64,
    moved: &[(i64, i64)],
) -> Result<bool> {
    let (ids, positions): (Vec<_>, Vec<_>) = moved.iter().copied().unzip();
    query!("select from contents where id = any($1) order by drive_id, hash for update", &ids)
        .execute(&mut *db)
        .await?;
    let done = query!(
        "update contents c set stored_file_id = $1, position = new.position
         from unnest($2::bigint[], $3::bigint[]) new (id, position)
         where c.id = new.id and c.stored_file_id = any($4)",
        new.id,
        &ids,
        &positions,
        old
    );
    if done.execute(&mut *db).await?.rows_affected() == 0 {
        return Ok(false);
    }
    crate::saving::finish(&mut *db, new.id, bytes).await?;
    forget_stored(db, old).await?;
    Ok(true)
}

/// Something in these files on the disk is damaged. They stay as they are until it is good again.
pub async fn damaged(db: impl PgExecutor<'_>, stored: &[i64]) -> Result<()> {
    query!("update stored_files set is_damaged = true where id = any($1)", stored)
        .execute(db)
        .await
        .map(drop)
}

/// Everything that must be in one file on the disk: the next one after this ID.
pub async fn next_after(db: impl PgExecutor<'_>, stored: i64) -> Result<Vec<Moving>> {
    query_as!(
        Moving,
        "select c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from contents c join stored_files s on s.id = c.stored_file_id
         where s.id = (
           select stored_file_id from contents where stored_file_id > $1
           order by stored_file_id limit 1
         )
         order by c.position",
        stored
    )
    .fetch_all(db)
    .await
}

/// The same for the one that was not read for the longest time, if that is a month ago.
pub async fn next_to_check(db: impl PgExecutor<'_>) -> Result<Vec<Moving>> {
    query_as!(
        Moving,
        "select c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from contents c join stored_files s on s.id = c.stored_file_id
         where s.id = (
           select id from stored_files
           where removed_at is null and checked_at < now() - interval '30 days'
             and saved_at is not null
           order by checked_at limit 1
         )
         order by c.position"
    )
    .fetch_all(db)
    .await
}

/// It was read completely.
pub async fn checked(db: impl PgExecutor<'_>, stored: i64, is_good: bool) -> Result<()> {
    let done = query!(
        "update stored_files set checked_at = now(), is_damaged = not $2 where id = $1",
        stored,
        is_good
    );
    done.execute(db).await.map(drop)
}

/// The names of all files that have or had these bytes.
pub async fn names(db: impl PgExecutor<'_>, content: i64) -> Result<Vec<String>> {
    query_scalar!(
        "select distinct n.name from versions v join nodes n on n.id = v.node_id
         where v.content_id = $1 limit 100",
        content
    )
    .fetch_all(db)
    .await
}

/// The newest files that must be on the disk.
pub async fn newest(db: impl PgExecutor<'_>) -> Result<Vec<String>> {
    query_scalar!(
        "select path from stored_files
         where id = any(array(select stored_file_id from contents order by id desc limit 10))"
    )
    .fetch_all(db)
    .await
}

/// Which of these files on the disk does the database not know?
pub async fn unknown(db: impl PgExecutor<'_>, paths: &[String]) -> Result<Vec<String>> {
    query_scalar!(
        r#"select path as "path!" from unnest($1::text[]) path
           where not exists (select from stored_files s where s.path = path.path)"#,
        paths
    )
    .fetch_all(db)
    .await
}
