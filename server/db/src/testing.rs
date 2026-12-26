//! Only for tests: an empty database of their own, already up to date.
#![expect(clippy::unwrap_used, reason = "a test may fail")]

use sqlx::{AssertSqlSafe, ConnectOptions, postgres::PgConnectOptions};
use uuid::Uuid;

use crate::Db;

/// `DATABASE_URL` says where. `./check server` starts a Postgres for it that is thrown away after.
pub async fn empty() -> Db {
    let postgres: PgConnectOptions = std::env::var("DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("test_{}", Uuid::now_v7().simple());
    let create = AssertSqlSafe(format!("create database {name}"));
    sqlx::query(create).execute(&mut postgres.connect().await.unwrap()).await.unwrap();
    Db::connect_with(postgres.database(&name)).await.unwrap()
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

pub async fn count(db: &Db, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

pub async fn id_of(db: &Db, person: &str) -> Uuid {
    let id = sqlx::query_scalar("select id from people where name = $1").bind(person);
    id.fetch_one(db).await.unwrap()
}
