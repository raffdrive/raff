//! Passkeys: logging in with a finger, a face or a security key.

use serde::Serialize;
use serde_json::Value;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

/// A line in the list of passkeys, as the website gets it.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Passkey {
    pub id: Uuid,
    pub name: String,
    #[serde(with = "rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

pub struct Found {
    pub id: Uuid,
    pub person: Uuid,
    pub data: Value,
}

/// False if this passkey exists already.
pub async fn add(
    db: impl PgExecutor<'_>,
    person: Uuid,
    credential_id: &[u8],
    data: Value,
    name: &str,
) -> Result<bool> {
    let done = query!(
        "insert into passkeys (person_id, credential_id, data, name) values ($1, $2, $3, $4)
         on conflict do nothing",
        person,
        credential_id,
        data,
        name
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// The passkeys of one person, oldest first.
pub async fn list(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Passkey>> {
    query_as!(
        Passkey,
        "select id, name, created_at, last_used_at
         from passkeys
         where person_id = $1
         order by created_at",
        person
    )
    .fetch_all(db)
    .await
}

pub async fn credential_ids(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Vec<u8>>> {
    query_scalar!("select credential_id from passkeys where person_id = $1", person)
        .fetch_all(db)
        .await
}

/// Whose passkey is this? Nothing if the person is switched off. Others who use the same passkey
/// wait until this one is done, so its counter only goes up.
pub async fn find(db: impl PgExecutor<'_>, credential_id: &[u8]) -> Result<Option<Found>> {
    query_as!(
        Found,
        "select k.id, k.person_id as person, k.data
         from passkeys k
         join people p on p.id = k.person_id
         where k.credential_id = $1 and p.disabled_at is null
         for update of k",
        credential_id
    )
    .fetch_optional(db)
    .await
}

/// Writes down that it was used, with its new counter.
pub async fn used(db: impl PgExecutor<'_>, id: Uuid, data: Value) -> Result<()> {
    query!("update passkeys set last_used_at = now(), data = $2 where id = $1", id, data)
        .execute(db)
        .await
        .map(drop)
}

/// Removes one and says its name. The person is checked too, so nobody can remove the passkey of
/// somebody else.
pub async fn remove(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<Option<String>> {
    query_scalar!(
        "delete from passkeys where id = $1 and person_id = $2 returning name",
        id,
        person
    )
    .fetch_optional(db)
    .await
}
