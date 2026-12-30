//! Logged-in devices.

use std::net::IpAddr;

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Kind {
    Web,
    Android,
    Iphone,
    Webdav,
}

#[derive(Debug, Clone, Copy, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Method {
    Password,
    Passkey,
    Sso,
}

pub struct New<'a> {
    pub person: Uuid,
    pub key_hash: &'a [u8],
    pub kind: Kind,
    pub method: Method,
    /// They just proved who they are.
    pub is_fresh: bool,
    pub name: &'a str,
    pub user_agent: &'a str,
    pub ip: IpAddr,
}

/// Who is asking, and with which device.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: Uuid,
    pub person: Uuid,
    pub name: String,
    pub email: String,
    pub is_admin: bool,
    /// They proved who they are in the last few minutes.
    pub confirmed: bool,
    /// Time to write down that it is used: the first time, once an hour, or when the address changed.
    pub write_use: bool,
}

/// A line in the list of devices, as the website and the app get it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: Uuid,
    /// One of [`Kind`], or something that only a newer Raff knows.
    pub kind: String,
    pub method: String,
    pub name: String,
    pub last_ip: String,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    pub last_used_at: OffsetDateTime,
    /// The device that asks for this list.
    pub current: bool,
}

/// Logs a device in. It ends 60 days after its last use. A program may only make a backup now and
/// then, so its password counts until somebody cancels it.
pub async fn start(db: impl PgExecutor<'_>, new: New<'_>) -> Result<Uuid> {
    query_scalar!(
        "insert into sessions
           (person_id, key_hash, kind, method, name, user_agent, first_ip, last_ip, ends_at,
            confirmed_at)
         values ($1, $2, $3, $4, $5, $6, $7::text::inet, $7::text::inet,
           case when $3 = 'webdav' then 'infinity' else now() + interval '60 days' end,
           case when $8 then now() else '-infinity' end)
         returning id",
        new.person,
        new.key_hash,
        new.kind as _,
        new.method as _,
        new.name,
        new.user_agent,
        new.ip.to_string(),
        new.is_fresh
    )
    .fetch_one(db)
    .await
}

/// Whose key is this? Nothing if the device has ended or the person is switched off. The password of
/// a program opens only the network drive, and nothing else opens that.
pub async fn check(
    db: impl PgExecutor<'_>,
    key_hash: &[u8],
    ip: IpAddr,
    is_program: bool,
) -> Result<Option<Session>> {
    query_as!(
        Session,
        r#"select s.id, p.id as person, p.name, p.email, p.is_admin,
             s.confirmed_at > now() - interval '10 minutes' as "confirmed!",
             s.last_used_at < now() - interval '1 hour'
               or (s.last_used_at < now() - interval '1 minute' and s.last_ip <> $2::text::inet)
               or s.last_used_at = s.created_at
               as "write_use!"
           from sessions s
           join people p on p.id = s.person_id
           where s.key_hash = $1
             and s.ends_at > now()
             and (s.kind = 'webdav') = $3
             and p.disabled_at is null"#,
        key_hash,
        ip.to_string(),
        is_program
    )
    .fetch_optional(db)
    .await
}

/// Writes down that it was used, so it stays logged in for another 60 days. With the real clock and
/// not `now()`, which is a little old: a device that is logged out at this very moment stays out.
pub async fn used(db: impl PgExecutor<'_>, session: Uuid, ip: IpAddr) -> Result<()> {
    query!(
        "update sessions
         set last_used_at = now(), last_ip = $2::text::inet,
           ends_at = greatest(ends_at, now() + interval '60 days')
         where id = $1 and ends_at > clock_timestamp()",
        session,
        ip.to_string()
    )
    .execute(db)
    .await
    .map(drop)
}

/// Is this device still logged in, at this very moment?
pub async fn is_in(db: impl PgExecutor<'_>, session: Uuid) -> Result<bool> {
    query_scalar!(
        r#"select exists (
             select from sessions where id = $1 and ends_at > clock_timestamp()
           ) as "is!""#,
        session
    )
    .fetch_one(db)
    .await
}

/// How this device was logged in. Nothing if it is not logged in any more, at this very moment.
pub async fn method(db: impl PgExecutor<'_>, session: Uuid) -> Result<Option<Method>> {
    query_scalar!(
        r#"select method as "method: Method" from sessions
           where id = $1 and ends_at > clock_timestamp()"#,
        session
    )
    .fetch_optional(db)
    .await
}

/// They just proved again who they are.
pub async fn confirm(db: impl PgExecutor<'_>, session: Uuid) -> Result<()> {
    query!("update sessions set confirmed_at = now() where id = $1", session)
        .execute(db)
        .await
        .map(drop)
}

/// This device knows who they are because `other` does, and for no longer than that. False if that one
/// is not logged in any more.
pub async fn confirm_like(db: impl PgExecutor<'_>, session: Uuid, other: Uuid) -> Result<bool> {
    query!(
        "update sessions s set confirmed_at = o.confirmed_at from sessions o
         where s.id = $1 and o.id = $2 and o.ends_at > clock_timestamp()",
        session,
        other
    )
    .execute(db)
    .await
    .map(|done| done.rows_affected() == 1)
}

/// The devices of one person, last used first.
pub async fn list(db: impl PgExecutor<'_>, person: Uuid, current: Uuid) -> Result<Vec<Device>> {
    query_as!(
        Device,
        r#"select id, kind, method, name, host(last_ip) as "last_ip!",
             created_at, last_used_at, id = $2 as "current!"
           from sessions
           where person_id = $1 and ends_at > now()
           order by last_used_at desc"#,
        person,
        current
    )
    .fetch_all(db)
    .await
}

/// Logs out the device with this key and says whose it was.
pub async fn end_key(db: impl PgExecutor<'_>, key_hash: &[u8]) -> Result<Option<(Uuid, Uuid)>> {
    let ended = query!(
        "update sessions
         set ends_at = now()
         where key_hash = $1 and ends_at > now()
         returning person_id, id",
        key_hash
    );
    Ok(ended.fetch_optional(db).await?.map(|ended| (ended.person_id, ended.id)))
}

/// Logs one device out and says which one it was. The person is checked too, so nobody can log
/// out somebody else's device.
pub async fn end(db: impl PgExecutor<'_>, person: Uuid, session: Uuid) -> Result<Option<String>> {
    query_scalar!(
        "update sessions
         set ends_at = now()
         where id = $1 and person_id = $2 and ends_at > now()
         returning name",
        session,
        person
    )
    .fetch_optional(db)
    .await
}

/// Logs out every device of a person except this one.
pub async fn end_others(db: impl PgExecutor<'_>, person: Uuid, keep: Uuid) -> Result<Vec<String>> {
    query_scalar!(
        "update sessions
         set ends_at = now()
         where person_id = $1 and id <> $2 and ends_at > now()
         returning name",
        person,
        keep
    )
    .fetch_all(db)
    .await
}

/// Logs out every device of a person.
pub async fn end_all(db: impl PgExecutor<'_>, person: Uuid) -> Result<()> {
    query!("update sessions set ends_at = now() where person_id = $1 and ends_at > now()", person)
        .execute(db)
        .await
        .map(drop)
}

/// Forgets devices that ended a month ago.
pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from sessions where ends_at < now() - interval '30 days'")
        .execute(db)
        .await
        .map(drop)
}
