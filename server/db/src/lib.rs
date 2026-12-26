//! The only part that speaks SQL. One file per area, with all its queries.

use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;
pub use sqlx::{Error, PgConnection, PgExecutor, PgPool as Db};

/// Several changes that happen together or not at all.
pub type Tx = sqlx::Transaction<'static, sqlx::Postgres>;

pub mod access;
pub mod actions;
pub mod changes;
pub mod codes;
pub mod drives;
pub mod files;
pub mod invitations;
pub mod login_steps;
pub mod passkeys;
pub mod people;
pub mod sessions;
pub mod settings;
pub mod sso;
#[cfg(feature = "testing")]
pub mod testing;

/// Opens the database. If Postgres is still starting, it waits. A wrong password or address in the
/// settings is an error at once.
pub async fn connect(url: &str) -> Result<Db, Error> {
    let options: sqlx::postgres::PgConnectOptions = url.parse()?;
    loop {
        let pool = PgPoolOptions::new().max_connections(20).acquire_timeout(Duration::from_secs(3));
        match pool.connect_with(options.clone()).await {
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

/// Brings the tables up to date. Each step happens completely or not at all, and when several
/// servers start together, one does it and the others wait.
pub async fn update(db: &Db) -> Result<(), Error> {
    updates().run(db).await?;
    keep_house(db).await
}

/// Small regular work: at every start, and then every hour.
pub async fn keep_house(db: &Db) -> Result<(), Error> {
    actions::make_room(db).await?;
    login_steps::forget_old(db).await?;
    invitations::forget_old(db).await?;
    sessions::forget_old(db).await
}

/// All steps in `migrations/`. A database that is newer than this program is fine, so the way back
/// from a bad update is to start the old program again.
pub fn updates() -> Migrator {
    let mut updates = sqlx::migrate!();
    updates.set_ignore_missing(true);
    updates
}
