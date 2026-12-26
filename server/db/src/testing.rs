//! Only for tests: an empty database of their own, already up to date.
#![expect(clippy::unwrap_used, reason = "a test may fail")]

use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, ConnectOptions, PgConnection};
use tokio::runtime::{Handle, RuntimeFlavor};
use uuid::Uuid;

use crate::{Db, drives};

/// `DATABASE_URL` says where. `./check server` starts a Postgres for it that is thrown away after.
pub async fn empty() -> Db {
    let postgres: PgConnectOptions = std::env::var("DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("test_{}", Uuid::now_v7().simple());
    let create = AssertSqlSafe(format!("create database {name}"));
    sqlx::query(create).execute(&mut postgres.connect().await.unwrap()).await.unwrap();
    // A test on one thread gets only one connection. So whatever needs a second one while it holds
    // the first is noticed: with many people at once, everybody would wait for ever. A test in which
    // several people really do something at the same moment needs `flavor = "multi_thread"`.
    let is_alone = Handle::current().runtime_flavor() == RuntimeFlavor::CurrentThread;
    let pool = PgPoolOptions::new().max_connections(if is_alone { 1 } else { 10 });
    let pool = pool.acquire_timeout(Duration::from_secs(5));
    pool.connect_with(crate::with_our_settings(postgres.database(&name))).await.unwrap()
}

/// Stops the program and starts it again: all connections are new.
pub async fn restart(db: Db) -> Db {
    db.close().await;
    Db::connect_with(PgConnectOptions::clone(&db.connect_options())).await.unwrap()
}

pub async fn ready() -> Db {
    let db = empty().await;
    crate::update(&db).await.unwrap();
    db
}

/// Changes something behind the back of the program, for example the time.
pub async fn run(db: &Db, sql: &'static str) {
    sqlx::query(sql).execute(db).await.unwrap();
}

pub async fn run_with(db: &Db, sql: &'static str, id: Uuid, text: &str, number: i16) {
    sqlx::query(sql).bind(id).bind(text).bind(number).execute(db).await.unwrap();
}

/// Somebody else moves a lot in this drive right now, until this connection is dropped.
pub async fn moving(db: &Db, drive: Uuid) -> PgConnection {
    let mut other = db.connect_options().connect().await.unwrap();
    sqlx::raw_sql("begin").execute(&mut other).await.unwrap();
    assert!(drives::try_lock(&mut other, &[drive]).await.unwrap());
    other
}

pub async fn count(db: &Db, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

pub async fn ids(db: &Db, sql: &'static str) -> Vec<Uuid> {
    sqlx::query_scalar(sql).fetch_all(db).await.unwrap()
}

pub async fn id_of(db: &Db, person: &str) -> Uuid {
    let id = sqlx::query_scalar("select id from people where name = $1").bind(person);
    id.fetch_one(db).await.unwrap()
}

pub async fn texts(db: &Db, sql: &'static str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(db).await.unwrap()
}

/// Waits until every save that is running right now has ended, also of other tests: they use the same
/// Postgres, and changes come only after the oldest one of all.
pub async fn settle(db: &Db) {
    let now = count(db, "select pg_current_xact_id()::text::bigint").await;
    let oldest = "select pg_snapshot_xmin(pg_current_snapshot())::text::bigint";
    while count(db, oldest).await <= now {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// Everything that must be true at any time, whatever happened before. Says what is not.
pub async fn mistakes(db: &Db) -> Vec<String> {
    let sql = "
        select 'counted ' || coalesce(u.bytes, 0) || ' bytes, but there are ' || coalesce(c.bytes, 0)
        from (select drive_id, sum(bytes) as bytes from drive_usage group by 1) u
        full join (select drive_id, sum(bytes) as bytes from contents group by 1) c using (drive_id)
        where coalesce(u.bytes, 0) <> coalesce(c.bytes, 0)
        union all
        select 'its newest version is missing: ' || n.name
        from nodes n left join versions v on v.id = n.version_id and v.node_id = n.id
        left join contents c on c.id = v.content_id
        where n.kind = 'file' and (v.id is null or v.replaced_at is not null
          or c.drive_id <> n.drive_id or c.bytes <> n.bytes)
        union all
        select 'is in something that is not a folder of this drive: ' || n.name
        from nodes n join nodes up on up.id = n.parent_id
        where up.kind <> 'folder' or up.drive_id <> n.drive_id
        union all
        select 'an old version without an end: ' || v.id
        from versions v join nodes n on n.id = v.node_id
        where v.replaced_at is null and n.version_id <> v.id
        union all
        select 'is used, but not saved or removed: ' || s.path
        from contents c join stored_files s on s.id = c.stored_file_id
        where s.saved_at is null or s.removed_at is not null";
    texts(db, sql).await
}

/// All bytes that must be on the disk: in which file, their fingerprint, how many and from where.
pub async fn contents(db: &Db) -> Vec<(String, Vec<u8>, i64, i64)> {
    let sql = "select path, hash, c.bytes, position from contents c
               join stored_files s on s.id = c.stored_file_id";
    sqlx::query_as(sql).fetch_all(db).await.unwrap()
}
