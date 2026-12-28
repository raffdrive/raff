//! Devices that hear about news without having Raff open.

use sqlx::{PgExecutor, PgTransaction, Result, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::news::NewsKind;

/// Where and how a device gets its messages.
#[derive(Debug, Clone)]
pub struct Place {
    pub endpoint: String,
    pub key: Vec<u8>,
    pub auth: Vec<u8>,
}

/// From now on this device gets messages there. A browser has only one such place, so whoever was
/// logged in there before gets none any more.
pub async fn set(tx: &mut PgTransaction<'_>, session: Uuid, place: &Place) -> Result<()> {
    query!(
        "delete from pushes
         where md5(endpoint) = md5($1) and endpoint = $1 and session_id <> $2",
        place.endpoint,
        session
    )
    .execute(&mut **tx)
    .await?;
    query!(
        "insert into pushes (session_id, endpoint, key, auth) values ($1, $2, $3, $4)
         on conflict (session_id) do update
           set endpoint = excluded.endpoint, key = excluded.key, auth = excluded.auth, paused_until = now()",
        session,
        place.endpoint,
        place.key,
        place.auth
    )
    .execute(&mut **tx)
    .await
    .map(drop)
}

/// Where this device gets its messages. Nothing if it gets none.
pub async fn endpoint(db: impl PgExecutor<'_>, session: Uuid) -> Result<Option<String>> {
    query_scalar!("select endpoint from pushes where session_id = $1", session)
        .fetch_optional(db)
        .await
}

pub async fn remove(db: impl PgExecutor<'_>, session: Uuid) -> Result<()> {
    query!("delete from pushes where session_id = $1", session).execute(db).await.map(drop)
}

/// The push service says that nobody is there. Meanwhile the device can have a new place.
pub async fn gone(db: impl PgExecutor<'_>, session: Uuid, endpoint: &str) -> Result<()> {
    query!("delete from pushes where session_id = $1 and endpoint = $2", session, endpoint)
        .execute(db)
        .await
        .map(drop)
}

/// One of the news for one device.
#[derive(Debug)]
pub struct ToPush {
    pub session: Uuid,
    pub endpoint: String,
    pub key: Vec<u8>,
    pub auth: Vec<u8>,
    pub id: Uuid,
    pub kind: NewsKind,
    pub at: OffsetDateTime,
    pub by: Option<String>,
    pub item: Option<Uuid>,
    pub is_folder: bool,
    pub name: Option<String>,
    pub ip: Option<String>,
    pub count: Option<i64>,
}

/// What nobody saw for a few seconds, for one device after the other, the oldest first. After an hour
/// it is too late, then it is only in the list.
pub async fn waiting(db: impl PgExecutor<'_>) -> Result<Vec<ToPush>> {
    query_as!(
        ToPush,
        r#"select p.session_id as session, p.endpoint, p.key, p.auth, w.id, w.kind as "kind: NewsKind", w.at,
             (select name from people where id = w.by_id) as by, n.id as "item?",
             coalesce(n.kind = 'folder', false) as "is_folder!",
             coalesce(n.name, w.detail ->> 'name') as name, w.detail ->> 'ip' as ip,
             (w.detail ->> 'count')::bigint as count
           from pushes p
           join sessions s on s.id = p.session_id and s.ends_at > now()
           join people q on q.id = s.person_id and q.disabled_at is null
           cross join lateral (
             select * from news
             where person_id = q.id and id > p.last_news and seen_at is null
               and session_id is distinct from s.id
               and at between now() - interval '1 hour' and now() - interval '5 seconds'
             order by id limit 100
           ) w
           left join lateral (
             select id, kind, name, access_of(q.id, id) as level from nodes where id = w.node_id
           ) n on n.level is not null
           where p.paused_until <= now() and (w.kind <> 'shared' or n.id is not null)
           order by p.session_id, w.id limit 500"#
    )
    .fetch_all(db)
    .await
}

/// This device got everything up to this one.
pub async fn sent(db: impl PgExecutor<'_>, session: Uuid, last: Uuid) -> Result<()> {
    query!("update pushes set last_news = $2 where session_id = $1", session, last)
        .execute(db)
        .await
        .map(drop)
}

/// It did not work, so this one waits for a minute and does not hold up the others.
pub async fn pause(db: impl PgExecutor<'_>, session: Uuid) -> Result<()> {
    query!(
        "update pushes set paused_until = now() + interval '1 minute' where session_id = $1",
        session
    )
    .execute(db)
    .await
    .map(drop)
}
