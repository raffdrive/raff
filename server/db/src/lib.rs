//! The only part that speaks SQL. One file per area, with all its queries.

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
pub use sqlx::{Error, PgPool as Db};

/// Opens the database. If Postgres is still starting, it waits. A wrong password or address in the
/// settings is an error at once.
pub async fn connect(url: &str) -> Result<Db, Error> {
    let options = url.parse()?;
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(3));
    loop {
        match pool.clone().connect_with(Clone::clone(&options)).await {
            Err(error @ (Error::Io(_) | Error::PoolTimedOut)) => {
                tracing::warn!(%error, "waiting for the database");
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            result => return result,
        }
    }
}

/// Is the database there right now?
pub async fn ping(db: &Db) -> Result<(), Error> {
    sqlx::query("select 1").execute(db).await.map(drop)
}
