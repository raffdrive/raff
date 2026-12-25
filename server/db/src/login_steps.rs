//! Logins that are half done, for example while somebody is at the SSO.

use serde::{Serialize, de::DeserializeOwned};
use sqlx::types::Json;
use sqlx::{PgExecutor, Result, query, query_scalar};

/// Remembers something for ten minutes.
pub async fn start(db: impl PgExecutor<'_>, key_hash: &[u8], data: impl Serialize) -> Result<()> {
    query!(
        "insert into login_steps (key_hash, data, expires_at)
         values ($1, $2, now() + interval '10 minutes')",
        key_hash,
        Json(data) as _
    )
    .execute(db)
    .await
    .map(drop)
}

/// Gives it back, only once and only in time.
pub async fn take<T: DeserializeOwned>(
    db: impl PgExecutor<'_>,
    key_hash: &[u8],
) -> Result<Option<T>> {
    let data = query_scalar!(
        "delete from login_steps where key_hash = $1 and expires_at > now() returning data",
        key_hash
    );
    let data = data.fetch_optional(db).await?;
    data.map(serde_json::from_value).transpose().map_err(|e| sqlx::Error::Decode(e.into()))
}

/// Forgets those that nobody finished.
pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from login_steps where expires_at < now()").execute(db).await.map(drop)
}
