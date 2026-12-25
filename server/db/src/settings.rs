//! Settings of this Raff.

use serde::{Serialize, de::DeserializeOwned};
use sqlx::types::Json;
use sqlx::{PgExecutor, Result, query, query_scalar};

/// The value of one setting. Nothing if it was never set.
pub async fn get<T: DeserializeOwned>(db: impl PgExecutor<'_>, name: &str) -> Result<Option<T>> {
    let value = query_scalar!("select value from settings where name = $1", name);
    let value = value.fetch_optional(db).await?;
    value.map(serde_json::from_value).transpose().map_err(|e| sqlx::Error::Decode(e.into()))
}

/// Sets it, or replaces what was there.
pub async fn set(db: impl PgExecutor<'_>, name: &str, value: impl Serialize) -> Result<()> {
    query!(
        "insert into settings (name, value) values ($1, $2)
         on conflict (name) do update set value = excluded.value, changed_at = now()",
        name,
        Json(value) as _
    )
    .execute(db)
    .await
    .map(drop)
}

/// Sets it only if it was never set. Of two that try at the same moment, one gets a yes.
pub async fn set_once(db: impl PgExecutor<'_>, name: &str, value: impl Serialize) -> Result<bool> {
    let done = query!(
        "insert into settings (name, value) values ($1, $2) on conflict do nothing",
        name,
        Json(value) as _
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// Forgets it.
pub async fn remove(db: impl PgExecutor<'_>, name: &str) -> Result<()> {
    query!("delete from settings where name = $1", name).execute(db).await.map(drop)
}
