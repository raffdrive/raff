//! Saving files. Their bytes are on the disk already. Everything here happens in one transaction,
//! so a file is there completely or not at all.

use serde::Deserialize;
use sqlx::{Error, PgConnection, PgExecutor, Result, query, query_as, query_scalar};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::cleaning::{count_needed, forget_stored};

/// What happens if a file with this name is there already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "camelCase")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum IfExists {
    /// This one becomes its newest version. If it is the same as the newest one, nothing changes.
    #[default]
    NewVersion,
    /// This one gets a number after its name.
    KeepBoth,
    /// This one is not saved.
    Skip,
}

/// A file on the disk that is still arriving. Nothing uses it yet.
#[derive(Debug, Clone)]
pub struct Arriving {
    pub id: i64,
    pub path: String,
}

/// Comes before the file itself, so nothing on the disk is ever unknown. There is a folder for
/// every day: old ones never change, which makes copies of the disk fast.
pub async fn begin(db: impl PgExecutor<'_>, ending: &str) -> Result<Arriving> {
    query_as!(
        Arriving,
        "insert into stored_files (path)
         values (to_char(now() at time zone 'utc', 'YYYY-MM-DD') || '/' || uuidv7() || $1)
         returning id, path",
        ending
    )
    .fetch_one(db)
    .await
}

/// Forgets a file that never became one. Nothing happens if it did.
pub async fn give_up(db: impl PgExecutor<'_>, arriving: i64) -> Result<bool> {
    let done = query!("delete from stored_files where id = $1 and saved_at is null", arriving);
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// From now on it counts.
pub async fn finish(db: &mut PgConnection, arriving: i64, bytes: i64) -> Result<()> {
    let done = query!(
        "update stored_files set saved_at = now(), bytes = $2 where id = $1 and saved_at is null",
        arriving,
        bytes
    );
    if done.execute(&mut *db).await?.rows_affected() == 0 {
        return Err(Error::RowNotFound); // it took so long that it was cleaned up
    }
    count_needed(db, &[arriving]).await // the drive can have most of it already
}

/// Something that has the name of a new file already.
#[derive(Debug, Clone)]
pub struct Existing {
    /// Which of the asked names it has, counted from 1.
    pub at: i64,
    pub id: Uuid,
    pub is_folder: bool,
    pub version: Option<Uuid>,
    /// The fingerprint of its newest version.
    pub hash: Option<Vec<u8>>,
    /// The disk lost the bytes of its newest version.
    pub is_damaged: bool,
}

/// What is there already with these names? Until this transaction ends, nobody else changes it.
pub async fn existing(
    db: impl PgExecutor<'_>,
    folders: &[Uuid],
    names: &[String],
) -> Result<Vec<Existing>> {
    query_as!(
        Existing,
        r#"select asked.at as "at!", n.id, n.kind = 'folder' as "is_folder!",
             n.version_id as version, c.hash as "hash?",
             coalesce(c.is_damaged, false) as "is_damaged!"
           from unnest($1::uuid[], $2::text[]) with ordinality asked (folder, name, at)
           join nodes n on n.parent_id = asked.folder and n.name collate "C" = asked.name
             and n.trashed_at is null
           left join versions v on v.id = n.version_id
           left join contents c on c.id = v.content_id
           order by n.id
           for no key update of n"#,
        folders,
        names
    )
    .fetch_all(db)
    .await
}

/// One of the asked folders. Something else can have its name.
#[derive(Debug)]
pub struct Folder {
    /// Which of the asked ones it is, counted from 1.
    pub at: i64,
    pub id: Uuid,
    pub is_folder: bool,
}

/// Which of these folders are there? Unlike with files, others may use them at the same time.
pub async fn folders(
    db: impl PgExecutor<'_>,
    above: &[Uuid],
    names: &[String],
) -> Result<Vec<Folder>> {
    query_as!(
        Folder,
        r#"select asked.at as "at!", n.id, n.kind = 'folder' as "is_folder!"
           from unnest($1::uuid[], $2::text[]) with ordinality asked (above, name, at)
           join nodes n on n.parent_id = asked.above and n.name collate "C" = asked.name
             and n.trashed_at is null"#,
        above,
        names
    )
    .fetch_all(db)
    .await
}

/// Makes the folders that are missing.
pub async fn add_folders(
    db: impl PgExecutor<'_>,
    drive: Uuid,
    person: Uuid,
    above: &[Uuid],
    names: &[String],
) -> Result<Vec<Uuid>> {
    query_scalar!(
        "insert into nodes (drive_id, parent_id, kind, name, changed_by)
         select $1, above, 'folder', name, $2 from unnest($3::uuid[], $4::text[]) new (above, name)
         on conflict (parent_id, name) where trashed_at is null do nothing
         returning id",
        drive,
        person,
        above,
        names
    )
    .fetch_all(db)
    .await
}

/// The bytes of files, as columns: sorted by fingerprint, each only once.
#[derive(Debug, Default)]
pub struct Contents {
    pub hashes: Vec<Vec<u8>>,
    pub bytes: Vec<i64>,
    pub positions: Vec<i64>,
}

#[derive(Debug)]
pub struct Saved {
    pub id: i64,
    pub hash: Vec<u8>,
    pub bytes: i64,
    /// The drive did not have it before.
    pub is_new: bool,
    /// It is in the file that is arriving, and not in another one from before.
    pub is_here: bool,
    /// The file on the disk that lost it.
    lost_by: Option<i64>,
}

/// What this drive has already is not stored again, only what the disk lost. Until this transaction
/// ends, nobody deletes any of them.
pub async fn add_contents(
    db: &mut PgConnection,
    drive: Uuid,
    arriving: i64,
    contents: &Contents,
) -> Result<Vec<Saved>> {
    let saved = query_as!(
        Saved,
        r#"insert into contents as c (drive_id, stored_file_id, hash, bytes, position)
           select $1, $2, * from unnest($3::bytea[], $4::bigint[], $5::bigint[])
           on conflict (drive_id, hash) do update set is_damaged = false,
             stored_file_id = case when c.is_damaged then $2 else c.stored_file_id end,
             position = case when c.is_damaged then excluded.position else c.position end
           returning c.id, c.hash, c.bytes, old.id is null as "is_new!",
             c.stored_file_id = $2 as "is_here!",
             case when old.is_damaged then old.stored_file_id end as lost_by"#,
        drive,
        arriving,
        &contents.hashes,
        &contents.bytes,
        &contents.positions
    );
    let saved = saved.fetch_all(&mut *db).await?;
    let lost_by: Vec<_> = saved.iter().filter_map(|content| content.lost_by).collect();
    if !lost_by.is_empty() {
        forget_stored(db, &lost_by).await?;
    }
    Ok(saved)
}

/// Counts used space, in one of 16 places, so that uploads at the same time rarely wait for each
/// other.
pub async fn use_space(db: impl PgExecutor<'_>, drive: Uuid, bytes: i64) -> Result<()> {
    query!(
        "insert into drive_usage (drive_id, slot, bytes) values ($1, floor(random() * 16), $2)
         on conflict (drive_id, slot) do update set bytes = drive_usage.bytes + excluded.bytes",
        drive,
        bytes
    )
    .execute(db)
    .await
    .map(drop)
}

/// Files with their newest version, as columns.
#[derive(Debug, Default)]
pub struct Files {
    pub ids: Vec<Uuid>,
    /// Only needed for new files.
    pub folders: Vec<Uuid>,
    pub names: Vec<String>,
    pub versions: Vec<Uuid>,
    /// The fingerprint of its bytes, and their ID as soon as they are saved.
    pub hashes: Vec<[u8; 32]>,
    pub contents: Vec<i64>,
    pub bytes: Vec<i64>,
    pub changed_at: Vec<Option<OffsetDateTime>>,
}

/// Adds new files. False if somebody else was faster and took one of the names: then nothing of
/// this transaction may stay.
pub async fn add_files(
    db: impl PgExecutor<'_>,
    drive: Uuid,
    person: Uuid,
    new: &Files,
) -> Result<bool> {
    let done = query!(
        "insert into nodes
           (drive_id, kind, changed_by, id, parent_id, name, version_id, bytes, changed_at)
         select $1, 'file', $2, id, folder, name, version, bytes, coalesce(changed_at, now())
         from unnest($3::uuid[], $4::uuid[], $5::text[], $6::uuid[], $7::bigint[],
           $8::timestamptz[]) new (id, folder, name, version, bytes, changed_at)
         on conflict (parent_id, name) where trashed_at is null do nothing",
        drive,
        person,
        &new.ids,
        &new.folders,
        &new.names,
        &new.versions,
        &new.bytes,
        &new.changed_at as _
    );
    Ok(done.execute(db).await?.rows_affected() == new.ids.len() as u64)
}

/// Gives files that are there a newer version.
pub async fn replace(db: impl PgExecutor<'_>, person: Uuid, files: &Files) -> Result<()> {
    query!(
        "with old as (
           update versions set replaced_at = now()
           where id in (select version_id from nodes where id = any($2))
         )
         update nodes n
         set version_id = new.version, bytes = new.bytes, has_old = true,
           changed_at = coalesce(new.changed_at, now()), changed_by = $1
         from unnest($2::uuid[], $3::uuid[], $4::bigint[], $5::timestamptz[])
           new (id, version, bytes, changed_at)
         where n.id = new.id",
        person,
        &files.ids,
        &files.versions,
        &files.bytes,
        &files.changed_at as _
    )
    .execute(db)
    .await
    .map(drop)
}

/// The versions themselves, for new files and for new versions of old ones.
pub async fn add_versions(db: impl PgExecutor<'_>, person: Uuid, files: &Files) -> Result<()> {
    query!(
        "insert into versions (created_by, id, node_id, content_id, changed_at)
         select $1, version, id, content, coalesce(changed_at, now())
         from unnest($2::uuid[], $3::uuid[], $4::bigint[], $5::timestamptz[])
           new (version, id, content, changed_at)",
        person,
        &files.versions,
        &files.ids,
        &files.contents,
        &files.changed_at as _
    )
    .execute(db)
    .await
    .map(drop)
}

/// Which of these names are taken in this folder?
pub async fn taken(db: impl PgExecutor<'_>, folder: Uuid, names: &[String]) -> Result<Vec<String>> {
    query_scalar!(
        r#"select name from nodes
           where parent_id = $1 and name collate "C" = any($2) and trashed_at is null"#,
        folder,
        names
    )
    .fetch_all(db)
    .await
}

/// Something that is there already with the name of a file that somebody wants to upload.
#[derive(Debug)]
pub struct There {
    /// Which of the asked files it is, counted from 1.
    pub at: i64,
    pub id: Uuid,
    pub is_file: bool,
    /// It looks like the same file: as many bytes, and changed at the same moment.
    pub is_same: bool,
    /// It was changed after the other one.
    pub is_newer: bool,
}

/// Looks for files by their path below this folder, such as `Trip/boat.jpg`.
pub async fn there(
    db: impl PgExecutor<'_>,
    folder: Uuid,
    paths: &[String],
    bytes: &[i64],
    changed_at: &[Option<OffsetDateTime>],
) -> Result<Vec<There>> {
    query_as!(
        There,
        r#"with recursive way as (
             select at, string_to_array(path, '/') as names, 1 as depth, $1::uuid as folder
             from unnest($2::text[]) with ordinality asked (path, at)
             union all
             select at, names, depth + 1, n.id
             from way join nodes n on n.parent_id = way.folder
               and n.name collate "C" = names[depth] and n.trashed_at is null
             where depth < cardinality(names)
           )
           select way.at as "at!", n.id, n.kind = 'file' as "is_file!",
             coalesce(n.kind = 'file' and n.bytes = ($3::bigint[])[way.at] and not c.is_damaged
               and n.changed_at = ($4::timestamptz[])[way.at], false) as "is_same!",
             coalesce(n.kind = 'file' and not c.is_damaged
               and n.changed_at > ($4::timestamptz[])[way.at], false) as "is_newer!"
           from way join nodes n on n.parent_id = way.folder
             and n.name collate "C" = names[depth] and n.trashed_at is null
           left join versions v on v.id = n.version_id
           left join contents c on c.id = v.content_id
           where depth = cardinality(names)"#,
        folder,
        paths,
        bytes,
        changed_at as _
    )
    .fetch_all(db)
    .await
}
