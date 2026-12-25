//! The 6-digit codes that some people type after their password, and the recovery codes for them.

use sqlx::{PgConnection, PgExecutor, Result, query, query_scalar};
use uuid::Uuid;

/// Turns the codes on, or replaces them. `secret` is locked, see the vault. `step` is the code that
/// they typed to turn it on, so it is used already.
pub async fn turn_on(
    db: &mut PgConnection,
    person: Uuid,
    secret: &[u8],
    step: i64,
    recovery: &[Vec<u8>],
) -> Result<()> {
    query!(
        "insert into person_secrets (person_id, totp_secret, totp_last_step) values ($1, $2, $3)
         on conflict (person_id) do update
           set totp_secret = excluded.totp_secret, totp_last_step = excluded.totp_last_step,
             changed_at = now()",
        person,
        secret,
        step
    )
    .execute(&mut *db)
    .await?;
    query!("delete from recovery_codes where person_id = $1", person).execute(&mut *db).await?;
    query!(
        "insert into recovery_codes (person_id, code_hash) select $1, unnest($2::bytea[])",
        person,
        recovery
    )
    .execute(db)
    .await
    .map(drop)
}

pub async fn turn_off(db: &mut PgConnection, person: Uuid) -> Result<()> {
    query!(
        "update person_secrets
         set totp_secret = null, totp_last_step = null, changed_at = now()
         where person_id = $1",
        person
    )
    .execute(&mut *db)
    .await?;
    query!("delete from recovery_codes where person_id = $1", person).execute(db).await.map(drop)
}

/// Nothing if the codes are off.
pub async fn secret(db: impl PgExecutor<'_>, person: Uuid) -> Result<Option<Vec<u8>>> {
    query_scalar!("select totp_secret from person_secrets where person_id = $1", person)
        .fetch_optional(db)
        .await
        .map(Option::flatten)
}

/// `step` counts the half minutes since 1970. Every code works once, so somebody who looks over a
/// shoulder comes too late.
pub async fn use_step(db: impl PgExecutor<'_>, person: Uuid, step: i64) -> Result<bool> {
    let done = query!(
        "update person_secrets
         set totp_last_step = $2
         where person_id = $1 and (totp_last_step is null or totp_last_step < $2)",
        person,
        step
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

pub async fn use_recovery(db: impl PgExecutor<'_>, person: Uuid, code_hash: &[u8]) -> Result<bool> {
    let done = query!(
        "delete from recovery_codes where person_id = $1 and code_hash = $2",
        person,
        code_hash
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

pub async fn recovery_left(db: impl PgExecutor<'_>, person: Uuid) -> Result<i64> {
    query_scalar!(r#"select count(*) as "count!" from recovery_codes where person_id = $1"#, person)
        .fetch_one(db)
        .await
}
