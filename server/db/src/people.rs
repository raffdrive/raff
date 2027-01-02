//! People and their passwords.

use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

/// A line in the list of people, for admins.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub is_admin: bool,
    /// Switched off: cannot log in, but their files and their name stay.
    pub is_off: bool,
    #[serde(with = "rfc3339::option")]
    pub last_seen_at: Option<OffsetDateTime>,
    /// Their link waits to be used until then.
    #[serde(with = "rfc3339::option")]
    pub invited_until: Option<OffsetDateTime>,
}

/// What an admin changes about somebody. What is missing stays as it is, even if another admin
/// changed it a moment ago.
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_admin: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_off: Option<bool>,
}

/// What a login needs to know.
pub struct Login {
    pub person: Uuid,
    pub password_hash: Option<String>,
    /// They type an authenticator code after the password.
    pub has_codes: bool,
}

/// Adds a person. Nothing if somebody has this email already.
pub async fn add(
    db: impl PgExecutor<'_>,
    name: &str,
    email: &str,
    is_admin: bool,
) -> Result<Option<Uuid>> {
    query_scalar!(
        "insert into people (name, email, is_admin) values ($1, $2, $3)
         on conflict do nothing
         returning id",
        name,
        email,
        is_admin
    )
    .fetch_optional(db)
    .await
}

/// The ID and the name of the first admin.
pub async fn first_admin(db: impl PgExecutor<'_>) -> Result<Option<(Uuid, String)>> {
    let admin = query!(
        "select id, name from people where is_admin and disabled_at is null order by id limit 1"
    );
    Ok(admin.fetch_optional(db).await?.map(|it| (it.id, it.name)))
}

/// Finds who wants to log in. Big and small letters in an email are the same.
pub async fn login(db: impl PgExecutor<'_>, email: &str) -> Result<Option<Login>> {
    query_as!(
        Login,
        r#"select p.id as person, s.password_hash as "password_hash?",
             s.totp_secret is not null as "has_codes!"
           from people p
           left join person_secrets s on s.person_id = p.id
           where lower(p.email) = lower($1) and p.disabled_at is null"#,
        email
    )
    .fetch_optional(db)
    .await
}

pub async fn password_hash(db: impl PgExecutor<'_>, person: Uuid) -> Result<Option<String>> {
    query_scalar!("select password_hash from person_secrets where person_id = $1", person)
        .fetch_optional(db)
        .await
        .map(Option::flatten)
}

/// Does one of these people still have a way to log in? Asked after a way went away, before that
/// counts.
pub async fn can_log_in(db: impl PgExecutor<'_>, people: &[Uuid]) -> Result<bool> {
    query_scalar!(
        r#"select
             exists (
               select from sso_identities i
               join sso_providers p on p.id = i.provider_id
               where i.person_id = any($1) and p.disabled_at is null
             )
             or not exists (select from settings where name = 'only_sso' and value = 'true') and (
               exists (select from passkeys where person_id = any($1))
               or exists (
                 select from person_secrets
                 where person_id = any($1) and password_hash is not null
               )
             ) as "can!""#,
        people
    )
    .fetch_one(db)
    .await
}

/// Changes the password, but only if `old` is still the one that counts. So of two changes at the
/// same moment, only the first one works.
pub async fn change_password(
    db: impl PgExecutor<'_>,
    person: Uuid,
    old: Option<&str>,
    new: &str,
) -> Result<bool> {
    let done = query!(
        "insert into person_secrets as s (person_id, password_hash) values ($1, $3)
         on conflict (person_id)
           do update set password_hash = excluded.password_hash, changed_at = now()
           where s.password_hash is not distinct from $2",
        person,
        old,
        new
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// Password, codes, passkeys and SSO: nothing of it lets anybody in any more.
pub async fn forget_ways_in(db: impl PgExecutor<'_>, person: Uuid) -> Result<()> {
    query!(
        "with
           recovery as (delete from recovery_codes where person_id = $1),
           keys as (delete from passkeys where person_id = $1),
           sso as (delete from sso_identities where person_id = $1)
         delete from person_secrets where person_id = $1",
        person
    )
    .execute(db)
    .await
    .map(drop)
}

/// These three have a meaning in a search, but people type them as they are.
pub(crate) fn as_typed(text: &str) -> String {
    text.replace('\\', r"\\").replace('%', r"\%").replace('_', r"\_")
}

/// Finds people by any part of their name or email, the newest first, at most 100.
pub async fn search(db: impl PgExecutor<'_>, text: &str) -> Result<Vec<Person>> {
    let text = as_typed(text);
    query_as!(
        Person,
        r#"with found as materialized (
             select * from people where name || ' ' || email ilike '%' || $1 || '%'
           )
           select p.id, p.name, p.email, p.is_admin, p.disabled_at is not null as "is_off!",
             (select max(last_used_at) from sessions where person_id = p.id) as last_seen_at,
             (select expires_at from invitations
              where person_id = p.id and expires_at > now()) as invited_until
           from found p
           order by p.id desc
           limit 100"#,
        text
    )
    .fetch_all(db)
    .await
}

/// Is this person switched on? Until this transaction ends, nobody else can change that, log them
/// in, or change how they log in.
///
/// Whoever locks more than one thing locks the person first. Otherwise two could wait for each
/// other.
pub async fn lock(db: impl PgExecutor<'_>, person: Uuid) -> Result<bool> {
    let found = query!(
        "select from people where id = $1 and disabled_at is null for no key update",
        person
    );
    Ok(found.fetch_optional(db).await?.is_some())
}

/// The language they read in, for the emails they get. Most of the time it is the same as before.
pub async fn reads(db: impl PgExecutor<'_>, person: Uuid, language: &str) -> Result<()> {
    query!("update people set language = $2 where id = $1 and language <> $2", person, language)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn language(db: impl PgExecutor<'_>, person: Uuid) -> Result<String> {
    query_scalar!("select language from people where id = $1", person).fetch_one(db).await
}

/// Is somebody with this email switched off?
pub async fn is_email_off(db: impl PgExecutor<'_>, email: &str) -> Result<bool> {
    query_scalar!(
        r#"select exists (
             select from people where lower(email) = lower($1) and disabled_at is not null
           ) as "is!""#,
        email
    )
    .fetch_one(db)
    .await
}

/// All admins. Until this transaction ends, nobody else can change them, so there is always one
/// left.
pub async fn lock_admins(db: impl PgExecutor<'_>) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select id from people where is_admin and disabled_at is null order by id
         for no key update"
    )
    .fetch_all(db)
    .await
}

pub enum Changed {
    Yes,
    NoSuchPerson,
    EmailTaken,
}

pub async fn change(db: impl PgExecutor<'_>, person: Uuid, new: &Change) -> Result<Changed> {
    let done = query!(
        "update people
         set name = coalesce($2, name), email = coalesce($3, email),
           is_admin = coalesce($4, is_admin),
           disabled_at = case
             when coalesce($5, disabled_at is not null) then coalesce(disabled_at, now())
           end
         where id = $1",
        person,
        new.name.as_deref(),
        new.email.as_deref(),
        new.is_admin,
        new.is_off
    );
    match done.execute(db).await {
        Ok(done) if done.rows_affected() == 0 => Ok(Changed::NoSuchPerson),
        Ok(_) => Ok(Changed::Yes),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(Changed::EmailTaken),
        Err(e) => Err(e),
    }
}

/// The name and the email of somebody who exists.
pub async fn who(db: impl PgExecutor<'_>, person: Uuid) -> Result<(String, String)> {
    let who = query!("select name, email from people where id = $1", person).fetch_one(db).await?;
    Ok((who.name, who.email))
}
