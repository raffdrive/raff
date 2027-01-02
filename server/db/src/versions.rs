//! Older versions of a file. They stay for some days after a newer one replaced them.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::saving::Files;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: Uuid,
    pub is_newest: bool,
    pub bytes: i64,
    /// When it was uploaded.
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    /// The name of who uploaded it.
    pub created_by: Option<String>,
}

/// The newest first, at most 1000.
pub async fn list(db: impl PgExecutor<'_>, file: Uuid, days: i32) -> Result<Vec<Version>> {
    query_as!(
        Version,
        r#"select v.id, v.replaced_at is null as "is_newest!", c.bytes, v.created_at,
             p.name as "created_by?"
           from versions v join contents c on c.id = v.content_id
           left join people p on p.id = v.created_by
           where v.node_id = $1
             and (v.replaced_at is null or v.replaced_at > now() - make_interval(days => $2))
           order by v.created_at desc, v.id desc
           limit 1000"#,
        file,
        days
    )
    .fetch_all(db)
    .await
}

/// The newest version and what is in it. Ask inside the transaction that holds this file. Otherwise
/// it can change a moment later.
pub async fn newest(db: impl PgExecutor<'_>, file: Uuid) -> Result<Option<(Uuid, Vec<u8>)>> {
    let newest = query!(
        "select v.id, c.hash from nodes n
         join versions v on v.id = n.version_id join contents c on c.id = v.content_id
         where n.id = $1",
        file
    );
    Ok(newest.fetch_optional(db).await?.map(|it| (it.id, it.hash)))
}

/// What an older version was.
#[derive(Debug)]
pub struct Old {
    pub content: i64,
    pub bytes: i64,
    pub changed_at: OffsetDateTime,
}

/// Nothing if this file has no such version, or if it is the newest one. Until this transaction
/// ends, nobody deletes it.
pub async fn find_old(
    db: impl PgExecutor<'_>,
    file: Uuid,
    version: Uuid,
    days: i32,
) -> Result<Option<Old>> {
    query_as!(
        Old,
        "select v.content_id as content, c.bytes, v.changed_at
         from versions v join contents c on c.id = v.content_id
         where v.id = $2 and v.node_id = $1 and v.replaced_at > now() - make_interval(days => $3)
         for update of v",
        file,
        version,
        days
    )
    .fetch_optional(db)
    .await
}

/// Which of these are there already as an older version, with exactly this date? Counted from 1.
pub async fn known(
    db: impl PgExecutor<'_>,
    files: &[Uuid],
    bytes: &[i64],
    changed_at: &[OffsetDateTime],
) -> Result<Vec<i64>> {
    query_scalar!(
        r#"select at as "at!" from unnest($1::uuid[], $2::bigint[], $3::timestamptz[])
             with ordinality asked (file, bytes, changed_at, at)
           where exists (
             select from versions v join contents c on c.id = v.content_id
             where v.node_id = asked.file and c.bytes = asked.bytes
               and v.changed_at = asked.changed_at and v.replaced_at is not null
           )"#,
        files,
        bytes,
        changed_at
    )
    .fetch_all(db)
    .await
}

/// Versions from before these files came into Raff. Their days begin now, so nobody loses them on
/// the day after moving. One that came before, when it was still the newest, does not come again:
/// some clouds forget the part of a second when a version gets old. Says how many are new.
pub async fn add_old(db: impl PgExecutor<'_>, person: Uuid, files: &Files) -> Result<i64> {
    query_scalar!(
        r#"with new as (
           insert into versions
             (created_by, id, node_id, content_id, changed_at, created_at, replaced_at)
           select $1, version, id, content, changed_at, changed_at, now()
           from unnest($2::uuid[], $3::uuid[], $4::bigint[], $5::timestamptz[])
             new (version, id, content, changed_at)
           where not exists (
             select from versions v where v.node_id = new.id and v.content_id = new.content
               and date_trunc('second', v.changed_at) = date_trunc('second', new.changed_at)
           )
           returning node_id
         ), done as (
           update nodes set has_old = true where id in (select node_id from new)
         )
         select count(*) as "count!" from new"#,
        person,
        &files.versions,
        &files.ids,
        &files.contents,
        &files.changed_at as _
    )
    .fetch_one(db)
    .await
}
