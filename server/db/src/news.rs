//! What somebody should know without looking for it: the bell.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::files::Node;

/// Nobody counts more than these.
const MANY: i64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "camelCase")]
pub enum NewsKind {
    /// Somebody shared something with me.
    Shared,
    /// Somebody logged in as me, with a device or from a place that is new.
    NewDevice,
    /// A file has a virus. For whoever saved it, and for admins like all that follow.
    Virus,
    /// The disk is nearly full.
    DiskLow,
    /// There is no room for uploads any more.
    DiskFull,
    /// The disk lost a part of some files.
    Damaged,
    /// The virus scanner does not answer.
    ScannerGone,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct News {
    pub id: Uuid,
    pub kind: NewsKind,
    #[serde(with = "rfc3339")]
    pub at: OffsetDateTime,
    /// The name of who did it.
    pub by: Option<String>,
    /// The file or folder. Nothing if I may not open it any more, or if it is not here.
    pub item: Option<Uuid>,
    /// Where it is, if I may open that.
    pub folder: Option<Uuid>,
    pub is_folder: bool,
    /// What it is called, or was called then. For a new device: the name of that.
    pub name: Option<String>,
    /// Where the new device was.
    pub ip: Option<String>,
    /// How many files are damaged.
    pub count: Option<i64>,
    pub is_seen: bool,
}

/// Tells a person, or everybody in a group, that this was shared with them.
pub async fn shared(
    db: impl PgExecutor<'_>,
    node: &Node,
    (person, group): (Option<Uuid>, Option<Uuid>),
    by: Uuid,
) -> Result<()> {
    query!(
        "insert into news (person_id, kind, node_id, by_id, detail)
         select id, 'shared', $1, $4, $5 from people
         where id <> $4 and id in (select $2 union select person_id from group_members where group_id = $3)",
        node.id,
        person,
        group,
        by,
        json!({ "name": node.name })
    )
    .execute(db)
    .await
    .map(drop)
}

/// It is closed for this person or group again, so nobody has to know that it was open.
pub async fn not_shared(db: impl PgExecutor<'_>, node: Uuid, whom: Uuid) -> Result<()> {
    query!(
        "delete from news where node_id = $1 and kind = 'shared'
           and person_id in (select $2 union select person_id from group_members where group_id = $2)",
        node,
        whom
    )
    .execute(db)
    .await
    .map(drop)
}

/// The same for whatever was open for this group: for one person who leaves it, or for all of them.
/// Ask this before they are gone.
pub async fn not_in_group(
    db: impl PgExecutor<'_>,
    group: Uuid,
    person: Option<Uuid>,
) -> Result<()> {
    query!(
        "delete from news
         where kind = 'shared' and node_id in (select node_id from access where group_id = $1)
           and person_id in (select person_id from group_members where group_id = $1)
           and person_id = coalesce($2, person_id)",
        group,
        person
    )
    .execute(db)
    .await
    .map(drop)
}

/// Tells somebody that they logged in with another device, or from another place, than before. Ask
/// this before the login is in the record. The first login ever is no news.
pub async fn new_device(
    db: impl PgExecutor<'_>,
    person: Uuid,
    session: Uuid,
    device: &str,
    ip: IpAddr,
) -> Result<()> {
    query!(
        "insert into news (person_id, kind, session_id, detail)
         select $1, 'new_device', $2, jsonb_build_object('name', $3::text, 'ip', $4::text)
         where exists (select from actions where person_id = $1 and action = 'login')
           and not exists (
             select from actions where person_id = $1 and action = 'login' and ip = $4::inet
               and detail ->> 'device' = $3 and at > now() - interval '90 days'
           )",
        person,
        session,
        device,
        ip.to_string()
    )
    .execute(db)
    .await
    .map(drop)
}

/// Tells admins and whoever saved it that this file has a virus.
pub async fn virus(db: impl PgExecutor<'_>, node: Uuid) -> Result<()> {
    query!(
        "insert into news (person_id, kind, node_id, detail)
         select p.id, 'virus', n.id, jsonb_build_object('name', n.name)
         from nodes n join versions v on v.id = n.version_id
         join people p on (p.is_admin and p.disabled_at is null) or p.id = v.created_by
         where n.id = $1",
        node
    )
    .execute(db)
    .await
    .map(drop)
}

/// Tells all admins that Raff needs help.
pub async fn trouble(db: impl PgExecutor<'_>, kind: NewsKind, detail: Value) -> Result<()> {
    query!(
        "insert into news (person_id, kind, detail)
         select id, $1, $2 from people where is_admin and disabled_at is null",
        kind as _,
        detail
    )
    .execute(db)
    .await
    .map(drop)
}

/// So many files are damaged right now.
pub async fn damaged(db: impl PgExecutor<'_>) -> Result<i64> {
    let count = query_scalar!(r#"select count(*) as "count!" from contents where is_damaged"#);
    count.fetch_one(db).await
}

/// The newest first. A device hears nothing about its own login.
pub async fn list(
    db: impl PgExecutor<'_>,
    person: Uuid,
    session: Uuid,
    after: Option<Uuid>,
    most: i64,
) -> Result<Vec<News>> {
    query_as!(
        News,
        r#"select w.id, w.kind as "kind: NewsKind", w.at, w.seen_at is not null as "is_seen!",
             (select name from people where id = w.by_id) as by, n.id as "item?",
             case when access_of($1, n.parent_id) is not null then n.parent_id end as folder,
             coalesce(n.kind = 'folder', false) as "is_folder!",
             coalesce(n.name, w.detail ->> 'name') as name,
             w.detail ->> 'ip' as ip, (w.detail ->> 'count')::bigint as count
           from news w
           left join lateral (
             select id, parent_id, kind, name, access_of($1, id) as level from nodes
             where id = w.node_id
           ) n on n.level is not null
           where w.person_id = $1 and w.session_id is distinct from $2
             and w.id < coalesce($3, uuid 'ffffffff-ffff-ffff-ffff-ffffffffffff')
           order by w.id desc limit $4"#,
        person,
        session,
        after,
        most
    )
    .fetch_all(db)
    .await
}

/// How many they have not seen, up to a hundred.
pub async fn unseen(db: impl PgExecutor<'_>, person: Uuid, session: Uuid) -> Result<i64> {
    query_scalar!(
        r#"select count(*) as "count!" from (
             select from news
             where person_id = $1 and seen_at is null and session_id is distinct from $2 limit $3
           ) unseen"#,
        person,
        session,
        MANY
    )
    .fetch_one(db)
    .await
}

/// They saw this one and everything before it. Nobody can say so about their own login: it may not be
/// them.
pub async fn seen(db: impl PgExecutor<'_>, person: Uuid, session: Uuid, last: Uuid) -> Result<()> {
    query!(
        "update news set seen_at = now()
         where person_id = $1 and session_id is distinct from $2 and seen_at is null and id <= $3",
        person,
        session,
        last
    )
    .execute(db)
    .await
    .map(drop)
}

/// After three months nobody asks for it any more.
pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from news where at < now() - interval '90 days'").execute(db).await.map(drop)
}

/// What somebody can switch off as mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "camelCase")]
pub enum Topic {
    /// Somebody shares something with me.
    Shares,
    /// A new device.
    Logins,
    /// A file has a virus.
    Viruses,
    /// For admins: whatever is wrong with this Raff.
    Server,
}

/// About these a person gets no mails.
pub async fn quiet(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Topic>> {
    query_scalar!(r#"select quiet as "quiet: Vec<Topic>" from people where id = $1"#, person)
        .fetch_one(db)
        .await
}

pub async fn set_quiet(db: impl PgExecutor<'_>, person: Uuid, quiet: &[Topic]) -> Result<()> {
    query!("update people set quiet = $2 where id = $1", person, quiet as _)
        .execute(db)
        .await
        .map(drop)
}

/// One line for a mail.
#[derive(Debug)]
pub struct ToMail {
    pub id: Uuid,
    pub person: Uuid,
    pub to: String,
    pub email: String,
    pub language: String,
    pub kind: NewsKind,
    pub by: Option<String>,
    pub item: Option<Uuid>,
    pub is_folder: bool,
    pub name: Option<String>,
    pub ip: Option<String>,
    pub count: Option<i64>,
}

/// What nobody saw for half a minute, in the order for one mail about all that belongs together. What
/// is shared can wait for the rest. After a day it is too late. Many files can have a virus one after
/// the other, so about those there is one mail in 20 minutes at most.
pub async fn to_mail(db: impl PgExecutor<'_>) -> Result<Vec<ToMail>> {
    query_as!(
        ToMail,
        r#"select w.id, p.id as person, p.name as "to", p.email, p.language, w.kind as "kind: NewsKind",
             (select name from people where id = w.by_id) as by, n.id as "item?",
             coalesce(n.kind = 'folder', false) as "is_folder!",
             coalesce(n.name, w.detail ->> 'name') as name, w.detail ->> 'ip' as ip,
             (w.detail ->> 'count')::bigint as count
           from news w
           cross join lateral (
             select * from people where id = w.person_id and disabled_at is null and mail_after <= now()
             offset 0 -- keeps Postgres looking up one person at a time
           ) p
           left join lateral (
             select id, kind, name, access_of(p.id, id) as level from nodes where id = w.node_id
           ) n on n.level is not null
           where w.mailed_at is null and w.seen_at is null
             and w.at between now() - interval '1 day' and now() - interval '30 seconds'
             and (w.kind <> 'shared' or n.id is not null)
             and case w.kind when 'shared' then 'shares' when 'new_device' then 'logins'
                   when 'virus' then 'viruses' else 'server' end <> all(p.quiet)
             and not (w.kind = 'virus' and exists (
               select from news
               where person_id = p.id and kind = 'virus' and mailed_at > now() - interval '20 minutes'
             ))
           order by w.kind = 'shared', p.id, w.kind, w.by_id, w.id limit 500"#
    )
    .fetch_all(db)
    .await
}

pub async fn mailed(db: impl PgExecutor<'_>, news: &[Uuid]) -> Result<()> {
    query!("update news set mailed_at = now() where id = any($1)", news).execute(db).await.map(drop)
}

/// Their address does not take it. The next try is in an hour.
pub async fn mail_later(db: impl PgExecutor<'_>, person: Uuid) -> Result<()> {
    query!("update people set mail_after = now() + interval '1 hour' where id = $1", person)
        .execute(db)
        .await
        .map(drop)
}
