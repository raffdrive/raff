//! Drives: the personal one of everybody, and shared ones.

use serde::Serialize;
use sqlx::{Error, PgConnection, PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Db;
use crate::access::Level;
use crate::files::Node;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub id: Uuid,
    /// Its top folder.
    pub folder: Uuid,
    /// Empty for a personal drive.
    pub name: String,
    pub is_mine: bool,
    pub level: Level,
    pub used_bytes: i64,
    /// Nothing means no limit.
    pub limit_bytes: Option<i64>,
}

/// The top folder of somebody's own drive. The first time, it is made.
pub async fn home(db: &Db, person: Uuid) -> Result<Uuid> {
    if let Some(home) = find_home(db, person).await? {
        return Ok(home);
    }
    add_personal(db, person).await?;
    find_home(db, person).await?.ok_or(Error::RowNotFound)
}

/// The same, but it makes nothing.
pub async fn find_home(db: impl PgExecutor<'_>, person: Uuid) -> Result<Option<Uuid>> {
    query_scalar!(
        "select n.id from drives d join nodes n on n.drive_id = d.id and n.parent_id is null
         where d.person_id = $1",
        person
    )
    .fetch_optional(db)
    .await
}

/// Every drive this person can open, their own one first.
pub async fn of_person(db: &Db, person: Uuid) -> Result<Vec<Drive>> {
    home(db, person).await?;
    list(db, person).await
}

async fn list(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Drive>> {
    query_as!(
        Drive,
        r#"with mine as (
             select node_id, level from access where person_id = $1
             union all
             select a.node_id, a.level from group_members m join access a using (group_id)
             where m.person_id = $1
           )
           select d.id, n.id as folder, d.name, d.person_id is not null as "is_mine!",
             max(mine.level) as "level!",
             (select coalesce(sum(bytes), 0)::bigint from drive_usage u where u.drive_id = d.id)
               as "used_bytes!",
             coalesce(d.limit_bytes, (select (value #>> '{}')::bigint from settings
               where name = 'drive_limit')) as limit_bytes
           from mine
           join nodes n on n.id = mine.node_id and n.parent_id is null and n.trashed_at is null
           join drives d on d.id = n.drive_id and coalesce(d.person_id, $1) = $1
           group by d.id, n.id
           order by d.person_id is null, d.name collate by_name, d.id"#,
        person
    )
    .fetch_all(db)
    .await
}

/// Several may ask at the same time, and only one makes it.
async fn add_personal(db: impl PgExecutor<'_>, person: Uuid) -> Result<()> {
    query!(
        "with drive as (
           insert into drives (person_id) values ($1) on conflict do nothing returning id
         ), top as (
           insert into nodes (drive_id, kind, name) select id, 'folder', '' from drive returning id
         )
         insert into access (node_id, person_id, level) select id, $1, 40 from top",
        person
    )
    .execute(db)
    .await
    .map(drop)
}

/// Until this transaction ends, the folders of these drives stay where they are. Everybody who adds
/// something asks for this, all at the same time. False if somebody has the [`lock`] of one of them:
/// then try again in a new transaction.
pub async fn try_hold(db: impl PgExecutor<'_>, drives: &[Uuid]) -> Result<bool> {
    query_scalar!(
        r#"select bool_and(pg_try_advisory_xact_lock_shared(hashtextextended(id::text, 0))) as "all!"
           from unnest($1::uuid[]) id"#,
        drives
    )
    .fetch_one(db)
    .await
}

/// Like [`lock`] for several drives, always in the same order. False if somebody else already has it
/// or waits for it: then try again in a new transaction. So per drive only one connection waits, and
/// only for those who are just adding something. Nobody new gets a turn meanwhile.
pub async fn try_lock(db: &mut PgConnection, drives: &[Uuid]) -> Result<bool> {
    let is_next = query_scalar!(
        r#"select bool_and(pg_try_advisory_xact_lock(hashtextextended(id::text, 1))) as "all!"
           from unnest($1::uuid[]) id"#,
        drives
    );
    if !is_next.fetch_one(&mut *db).await? {
        return Ok(false);
    }
    wait_at_most(&mut *db, "5s").await?;
    for drive in drives {
        match lock(&mut *db, *drive).await {
            Err(Error::Database(e)) if e.code().as_deref() == Some("55P03") => return Ok(false),
            done => done?,
        }
    }
    wait_at_most(db, "0").await.map(|()| true) // for ever, as always
}

async fn wait_at_most(db: impl PgExecutor<'_>, time: &str) -> Result<()> {
    query!("select from set_config('lock_timeout', $1, true)", time).execute(db).await.map(drop)
}

/// Until this transaction ends, nobody else moves folders in this drive or adds something. Two moves
/// at the same time could put two folders into each other.
pub async fn lock(db: impl PgExecutor<'_>, drive: Uuid) -> Result<()> {
    query!("select pg_advisory_xact_lock(hashtextextended($1::uuid::text, 0))", drive)
        .execute(db)
        .await
        .map(drop)
}

/// How many bytes still fit into this drive, big uploads that are still running counted completely.
/// Nothing means that there is no limit. Small files at the same moment can go over it a little, so
/// that they do not have to wait for each other.
pub async fn room(db: impl PgExecutor<'_>, drive: Uuid) -> Result<Option<i64>> {
    query_scalar!(
        r#"select coalesce(d.limit_bytes, (select (value #>> '{}')::bigint from settings
               where name = 'drive_limit'))
             - (select coalesce(sum(bytes), 0)::bigint from drive_usage u where u.drive_id = d.id)
             - (select coalesce(sum(bytes_total), 0)::bigint from uploads u
                where u.drive_id = d.id and stored_file_id is not null)
           from drives d where d.id = $1"#,
        drive
    )
    .fetch_one(db)
    .await
}

/// Until this transaction ends, nobody else can lock it. So [`room`] stays right.
pub async fn lock_room(db: impl PgExecutor<'_>, drive: Uuid) -> Result<()> {
    query!("select from drives where id = $1 for no key update", drive).execute(db).await.map(drop)
}

/// A line in the list of drives, for admins.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DriveDetails {
    pub id: Uuid,
    /// Its top folder.
    pub folder: Uuid,
    /// Of a shared drive, or the name of whose drive it is.
    pub name: String,
    pub is_shared: bool,
    pub used_bytes: i64,
    /// Its own limit. Nothing if the one for all drives counts.
    pub limit_bytes: Option<i64>,
    /// The legal hold on all of it.
    pub hold: Option<Uuid>,
}

/// Shared drives with this in their name, and the drives of people with this in their name or
/// email. Without a text: all shared drives. At most 1000.
pub async fn search(db: impl PgExecutor<'_>, text: &str) -> Result<Vec<DriveDetails>> {
    let text = crate::people::as_typed(text);
    query_as!(
        DriveDetails,
        r#"with owners as materialized (
             select id, name from people where name || ' ' || email ilike '%' || $1 || '%'
           ), found as (
             select id, name, true as is_shared, limit_bytes from drives
             where person_id is null and name ilike '%' || $1 || '%'
             union all
             select d.id, o.name, false, d.limit_bytes
             from owners o join drives d on d.person_id = o.id where $1 <> ''
           )
           select f.id as "id!", n.id as folder, f.name as "name!", is_shared as "is_shared!",
             (select coalesce(sum(bytes), 0)::bigint from drive_usage u where u.drive_id = f.id)
               as "used_bytes!",
             limit_bytes, (select k.id from keeps k where k.node_id = n.id limit 1) as hold
           from found f join nodes n on n.drive_id = f.id and n.parent_id is null
           order by is_shared desc, f.name collate by_name, f.id
           limit 1000"#,
        text
    )
    .fetch_all(db)
    .await
}

/// Makes a shared drive. Nobody can open it yet. Gives back its ID and its top folder.
pub async fn add_shared(
    db: impl PgExecutor<'_>,
    name: &str,
    limit_bytes: Option<i64>,
) -> Result<(Uuid, Uuid)> {
    let new = query!(
        "with drive as (insert into drives (name, limit_bytes) values ($1, $2) returning id)
         insert into nodes (drive_id, kind, name) select id, 'folder', '' from drive
         returning drive_id, id",
        name,
        limit_bytes
    );
    new.fetch_one(db).await.map(|new| (new.drive_id, new.id))
}

/// The top folder of the oldest shared drive with this name.
pub async fn named(db: impl PgExecutor<'_>, name: &str) -> Result<Option<Uuid>> {
    query_scalar!(
        "select n.id from drives d join nodes n on n.drive_id = d.id and n.parent_id is null
         where d.person_id is null and d.name = $1 order by d.id limit 1",
        name
    )
    .fetch_optional(db)
    .await
}

/// Somebody who may manage this folder, best an admin.
pub async fn manager(db: impl PgExecutor<'_>, folder: Uuid) -> Result<Option<Uuid>> {
    query_scalar!(
        "select id from people where disabled_at is null and access_of(id, $1) >= 30
         order by is_admin desc, id limit 1",
        folder
    )
    .fetch_optional(db)
    .await
}

/// Changes the limit, and the name of a shared drive. Says whether there is such a drive.
pub async fn change(
    db: impl PgExecutor<'_>,
    id: Uuid,
    name: Option<&str>,
    limit_bytes: Option<i64>,
) -> Result<bool> {
    let done = query!(
        "update drives set limit_bytes = $3,
           name = case when person_id is null then coalesce($2, name) else name end
         where id = $1",
        id,
        name,
        limit_bytes
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// Deletes a shared drive, if really nothing is in it any more. Needs [`lock`].
pub async fn remove(db: impl PgExecutor<'_>, id: Uuid) -> Result<bool> {
    let done = query!(
        "with top as (
           delete from nodes where drive_id = $1 and parent_id is null
             and not exists (select from nodes n where n.drive_id = $1 and n.parent_id is not null)
             and exists (select from drives where id = $1 and person_id is null)
           returning drive_id
         )
         delete from drives where id in (select drive_id from top)",
        id
    );
    match done.execute(db).await {
        // Something is on its way into it right now, or on its way out.
        Err(Error::Database(e)) if e.is_foreign_key_violation() => Ok(false),
        done => Ok(done?.rows_affected() == 1),
    }
}

/// The top folder of a shared drive, if this is one.
pub async fn shared(db: impl PgExecutor<'_>, folder: Uuid) -> Result<Option<Node>> {
    let drive = query_scalar!(
        "select d.id from nodes n join drives d on d.id = n.drive_id
         where n.id = $1 and n.parent_id is null and d.person_id is null",
        folder
    );
    Ok(drive.fetch_optional(db).await?.map(|drive| Node {
        id: folder,
        drive,
        parent: None,
        is_folder: true,
        name: String::new(),
        level: Level::Manage,
    }))
}

/// A drive in the export.
pub struct Exported {
    pub id: Uuid,
    /// Its top folder.
    pub folder: Uuid,
    pub is_shared: bool,
    /// Its name, or the email of its owner.
    pub name: String,
}

/// Every drive there is, one after the other: the next one after this ID.
pub async fn next_after(db: impl PgExecutor<'_>, id: Uuid) -> Result<Option<Exported>> {
    query_as!(
        Exported,
        r#"select d.id, n.id as folder, d.person_id is null as "is_shared!",
             coalesce(p.email, d.name) as "name!"
           from (select * from drives where id > $1 order by id limit 1) d
           join nodes n on n.drive_id = d.id and n.parent_id is null
           left join people p on p.id = d.person_id"#,
        id
    )
    .fetch_optional(db)
    .await
}
