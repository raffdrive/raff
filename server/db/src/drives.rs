//! Drives: the personal one of everybody, and shared ones.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Db;
use crate::access::Level;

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

/// Every drive this person can open, their own one first. The first time, it is made.
pub async fn of_person(db: &Db, person: Uuid) -> Result<Vec<Drive>> {
    let drives = list(db, person).await?;
    if drives.iter().any(|drive| drive.is_mine) {
        return Ok(drives);
    }
    add_personal(db, person).await?;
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
           join drives d on d.id = n.drive_id and (d.person_id is null or d.person_id = $1)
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

/// Until this transaction ends, the folders of this drive stay where they are. Everybody who adds
/// something asks for this, all at the same time. Only [`lock`] has to wait for them.
pub async fn hold(db: impl PgExecutor<'_>, drive: Uuid) -> Result<()> {
    query!("select pg_advisory_xact_lock_shared(hashtextextended($1::uuid::text, 0))", drive)
        .execute(db)
        .await
        .map(drop)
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
                where u.drive_id = d.id and node_id is null)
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
