//! People and their passwords.

use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use uuid::Uuid;

/// What a login needs to know.
pub struct Login {
    pub person: Uuid,
    pub password_hash: Option<String>,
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

/// Finds who wants to log in. Big and small letters in an email are the same.
pub async fn login(db: impl PgExecutor<'_>, email: &str) -> Result<Option<Login>> {
    query_as!(
        Login,
        r#"select p.id as person, s.password_hash as "password_hash?"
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
