//! What a helper has not looked into yet, and what it saw.

use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Db;
use crate::changes::{self, Kind};
use crate::cleaning::{self, OnDisk};

/// The newest one that nobody is busy with, and its drive: somebody has the folder open right now.
pub async fn next(db: impl PgExecutor<'_>, busy: &[i64]) -> Result<Option<(Uuid, OnDisk)>> {
    let next = query!(
        "select c.drive_id, c.id, s.id as stored, s.path, c.hash, c.bytes, c.position
         from contents c join stored_files s on s.id = c.stored_file_id
         where c.id = any(array(
           select id from contents where looked is null and not is_damaged
           order by id desc limit 1 + cardinality($1::bigint[])
         )) and c.id <> all($1)
         order by c.id desc limit 1",
        busy
    );
    Ok(next.fetch_optional(db).await?.map(|it| {
        let (id, stored, path, hash) = (it.id, it.stored, it.path, it.hash);
        (it.drive_id, OnDisk { id, stored, path, hash, bytes: it.bytes, position: it.position })
    }))
}

/// So many files in these drives are still waiting for it. After 10,000 nobody counts any more.
pub async fn unread(db: impl PgExecutor<'_>, drives: &[Uuid]) -> Result<i64> {
    query_scalar!(
        r#"select count(*) as "count!" from (
             select from contents
             where looked is null and not is_damaged and drive_id = any($1) limit 10000
           ) waiting"#,
        drives
    )
    .fetch_one(db)
    .await
}

/// So many are waiting in all drives, and so many could not be read, without those in the trash. After
/// a million, nobody counts any more.
pub async fn left(db: impl PgExecutor<'_>) -> Result<(i64, i64)> {
    let left = query!(
        r#"select
             (select count(*) from (
               select from contents where looked is null and not is_damaged
               order by id limit 1000000
             ) waiting) as "waiting!",
             (select count(*) from (
               select id from contents where looked = 'failed' order by id limit 1000000
             ) c cross join lateral (
               select from versions v join nodes n on n.version_id = v.id and n.trashed_at is null
               where v.content_id = c.id limit 1
             ) somewhere) as "failed!""#
    );
    left.fetch_one(db).await.map(|it| (it.waiting, it.failed))
}

/// A file that could not be read.
#[derive(Debug, Serialize, ToSchema)]
pub struct Failed {
    pub id: Uuid,
    pub name: String,
    /// The name of its shared drive, or of the person whose drive it is in.
    pub drive: String,
    /// The same file can be there many times, also with other names. This is one of them.
    pub places: i64,
    pub bytes: i64,
    pub why: String,
}

/// The newest ones, at most 100. What is in the trash is left out.
pub async fn failed(db: impl PgExecutor<'_>) -> Result<Vec<Failed>> {
    query_as!(
        Failed,
        r#"select n.id, n.name, coalesce(p.name, d.name) as "drive!", n.places as "places!", n.bytes,
             c.look_note as "why!"
           from (
             select id, drive_id, look_note from contents where looked = 'failed'
             order by id desc limit 1000
           ) c
           cross join lateral (
             select n.id, n.name, n.bytes, count(*) over () as places
             from versions v join nodes n on n.version_id = v.id and n.trashed_at is null
             where v.content_id = c.id
             order by n.id limit 1
           ) n
           join drives d on d.id = c.drive_id left join people p on p.id = d.person_id
           order by c.id desc limit 100"#
    )
    .fetch_all(db)
    .await
}

pub async fn try_again(db: impl PgExecutor<'_>) -> Result<()> {
    query!(
        "with failed as (
           select id from contents where looked = 'failed' order by id limit 1000000
         ), held as (
           select id from contents where id = any(array(select id from failed))
           order by drive_id, hash
           for update
         )
         update contents set looked = null, look_note = null
         where id = any(array(select id from held))"
    )
    .execute(db)
    .await
    .map(drop)
}

/// What a file is, whatever its name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum FileKind {
    Pdf,
    /// Letters, books and slides.
    Doc,
    Sheet,
    Picture,
    Video,
    Sound,
    Text,
    Zip,
}

/// What was seen in one content.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub id: i64,
    pub kind: Option<FileKind>,
    pub has_small: bool,
    pub has_large: bool,
    /// Without words, nobody can learn what it is about. There may be some in the picture.
    pub has_words: bool,
    /// What went wrong. Nobody tries it again by itself.
    pub note: Option<String>,
}

/// Files whose bytes say something else than their name. One at a time: whoever moves a folder with
/// all its files right now would otherwise wait for this, and this for them.
pub async fn say_what_they_are(db: &Db, seen: &[Seen]) -> Result<()> {
    let ids: Vec<_> = seen.iter().map(|seen| seen.id).collect();
    let kinds: Vec<_> = seen.iter().map(|seen| seen.kind).collect();
    let wrong = query!(
        r#"select n.id, v.id as version, what_is(n.kind, n.name, seen.kind) as "what!"
           from unnest($1::bigint[], $2::text[]) seen (id, kind)
           join versions v on v.content_id = seen.id join nodes n on n.version_id = v.id
           where n.what <> what_is(n.kind, n.name, seen.kind)"#,
        &ids,
        &kinds as _
    );
    for file in wrong.fetch_all(db).await? {
        let (id, version, what) = (file.id, file.version, file.what);
        query!("update nodes set what = $3 where id = $1 and version_id = $2", id, version, what)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Writes it down, and tells everybody who has one of these files open if that shows something new:
/// a picture, or what a file is whose name does not say it.
pub async fn done(db: &mut PgConnection, seen: &[Seen]) -> Result<()> {
    let ids: Vec<_> = seen.iter().map(|seen| seen.id).collect();
    let small: Vec<_> = seen.iter().map(|seen| seen.has_small).collect();
    let large: Vec<_> = seen.iter().map(|seen| seen.has_large).collect();
    let words: Vec<_> = seen.iter().map(|seen| seen.has_words).collect();
    let notes: Vec<_> = seen.iter().map(|seen| seen.note.clone()).collect();
    let kinds: Vec<_> = seen.iter().map(|seen| seen.kind).collect();
    cleaning::hold(&mut *db, &ids).await?;
    let drives = query!(
        r#"with done as (
             update contents c
             set looked = case when seen.note is null then 'done' else 'failed' end,
               look_note = seen.note, has_small = seen.small, has_large = seen.large,
               file_kind = seen.kind, is_learned = not (seen.words and is_worth_learning(seen.id)),
               may_have_writing = seen.note is null and not seen.words
                 and coalesce(seen.kind in ('picture', 'pdf'), false)
                 and not exists (select from writings w where w.hash = c.hash)
             from unnest($1::bigint[], $2::bool[], $3::bool[], $4::text[], $5::text[], $6::bool[])
               seen (id, small, large, note, kind, words)
             where c.id = seen.id
             returning c.id, new.has_small and not old.has_small as has_picture,
               new.file_kind is distinct from old.file_kind as has_kind
           )
           select n.drive_id, array_agg(n.id) as "nodes!"
           from done join versions v on v.content_id = done.id join nodes n on n.version_id = v.id
           where done.has_picture or done.has_kind and n.name not like '_%.%'
           group by n.drive_id"#,
        &ids,
        &small,
        &large,
        &notes as _,
        &kinds as _,
        &words
    );
    for drive in drives.fetch_all(&mut *db).await? {
        changes::add(&mut *db, drive.drive_id, &drive.nodes, Kind::Saved).await?;
    }
    Ok(())
}

/// Its picture is gone from the disk. If it never had one, nothing happens.
pub async fn picture_again(db: impl PgExecutor<'_>, content: i64, is_large: bool) -> Result<()> {
    query!(
        "update contents set looked = null, has_small = false, has_large = false
         where id = $1 and looked is not null and case when $2 then has_large else has_small end",
        content,
        is_large
    )
    .execute(db)
    .await
    .map(drop)
}

/// All words are gone. Some at a time, so nobody has to wait for this.
pub async fn all_again(db: &Db) -> Result<()> {
    let mut last = Some(0);
    while let Some(after) = last {
        let again = query_scalar!(
            "with part as (select id from contents where id > $1 order by id limit 5000), held as (
               select id from contents where id = any(array(select id from part))
               order by drive_id, hash
               for update
             ), again as (
               update contents set looked = null where id = any(array(select id from held))
             )
             select max(id) from part",
            after
        );
        last = again.fetch_one(db).await?;
    }
    Ok(())
}

/// A content that is gone.
#[derive(Debug)]
pub struct Forgotten {
    pub id: i64,
    pub drive: Uuid,
    pub hash: Vec<u8>,
    /// Somebody uploaded it again, so its words stay.
    pub is_back: bool,
    /// Another drive has it too, so its pictures stay.
    pub is_elsewhere: bool,
}

pub async fn forgotten(db: impl PgExecutor<'_>) -> Result<Vec<Forgotten>> {
    query_as!(
        Forgotten,
        r#"select f.id, f.drive_id as drive, f.hash,
             exists (select from contents c where c.hash = f.hash and c.drive_id = f.drive_id)
               as "is_back!",
             exists (select from contents c where c.hash = f.hash) as "is_elsewhere!"
           from forgotten_contents f order by f.id limit 500"#
    )
    .fetch_all(db)
    .await
}

/// What was found out about them goes with the last of them.
pub async fn cleaned(db: impl PgExecutor<'_>, ids: &[i64]) -> Result<()> {
    query!(
        "with gone as (
           delete from forgotten_contents where id = any($1) returning hash
         ), nowhere as (
           select hash from gone where not exists (select from contents c where c.hash = gone.hash)
         ), meaning as (
           delete from meanings where hash = any(array(select hash from nowhere))
         )
         delete from writings where hash = any(array(select hash from nowhere))",
        ids
    )
    .execute(db)
    .await
    .map(drop)
}
