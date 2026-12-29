//! The only part that speaks SQL. One file per area, with all its queries.

use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
pub use sqlx::{Error, PgConnection, PgExecutor, PgPool as Db};

/// Several changes that happen together or not at all.
pub type Tx = sqlx::Transaction<'static, sqlx::Postgres>;

pub mod access;
pub mod actions;
pub mod activity;
pub mod changes;
pub mod cleaning;
pub mod codes;
pub mod drives;
pub mod files;
pub mod groups;
pub mod invitations;
pub mod keeps;
pub mod learning;
pub mod links;
pub mod lists;
pub mod login_steps;
pub mod looking;
pub mod moving;
pub mod network;
pub mod news;
pub mod passkeys;
pub mod people;
pub mod pushes;
pub mod reading;
pub mod saved_searches;
pub mod saving;
pub mod scanning;
pub mod search;
pub mod sessions;
pub mod settings;
pub mod sso;
pub mod storage;
pub mod tags;
#[cfg(feature = "testing")]
pub mod testing;
pub mod trash;
pub mod uploads;
pub mod versions;

/// Opens the database. If Postgres is still starting, it waits. A wrong password or address in the
/// settings is an error at once.
pub async fn connect(url: &str) -> Result<Db, Error> {
    let options = with_our_settings(url.parse()?);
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

/// Postgres keeps a plan that it made for a small table, also when the table grows fast. Reading all
/// of it was right then, and is terribly slow later. None of our queries ever needs that. And it
/// compiles (jit) what looks like a lot of work, which takes longer than any of our queries.
fn with_our_settings(options: PgConnectOptions) -> PgConnectOptions {
    options.options([("enable_seqscan", "off"), ("jit", "off")])
}

/// Two transactions waited for each other, and Postgres ended this one. It works the next time.
pub fn is_worth_another_try(error: &Error) -> bool {
    let code = error.as_database_error().and_then(|error| error.code());
    matches!(code.as_deref(), Some("40001" | "40P01"))
}

/// Is the database there right now?
pub async fn ping(db: &Db) -> Result<(), Error> {
    sqlx::query("select 1").execute(db).await.map(drop)
}

/// So much it needs on the disk.
pub async fn bytes(db: &Db) -> Result<i64, Error> {
    let bytes = "select pg_database_size(current_database())";
    sqlx::query_scalar(bytes).fetch_one(db).await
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
    changes::forget_old(db).await?;
    invitations::forget_old(db).await?;
    news::forget_old(db).await?;
    network::forget_old(db).await?;
    sessions::forget_old(db).await
}

/// All steps in `migrations/`. A database that is newer than this program is fine, so the way back
/// from a bad update is to start the old program again.
pub fn updates() -> Migrator {
    let mut updates = sqlx::migrate!();
    updates.set_ignore_missing(true);
    updates
}
