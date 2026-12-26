//! An update must be safe to try: a broken one changes nothing, and the old program still works after.

use raff_db::{settings, testing, updates};
use sqlx::migrate::{Migration, MigrationType, Migrator};
use sqlx::{AssertSqlSafe, SqlSafeStr, query};

/// All real steps, and one more that a future version might bring.
fn future_version(sql: &'static str) -> Migrator {
    let mut steps: Vec<_> = updates().iter().cloned().collect();
    let sql = AssertSqlSafe(sql).into_sql_str();
    steps.push(Migration::new(9999, "future".into(), MigrationType::Simple, sql, false));
    Migrator::with_migrations(steps)
}

#[tokio::test]
async fn a_broken_update_changes_nothing() {
    let db = testing::ready().await;
    let broken = future_version("alter table people add nickname text; select 1 / 0;");
    broken.run(&db).await.unwrap_err();

    let db = testing::restart(db).await;
    query("select nickname from people").execute(&db).await.unwrap_err();
    raff_db::update(&db).await.unwrap();
    settings::set(&db, "still", "works").await.unwrap();
}

#[tokio::test]
async fn the_old_program_works_with_a_newer_database() {
    let db = testing::ready().await;
    future_version("alter table settings add note text;").run(&db).await.unwrap();

    let db = testing::restart(db).await;
    raff_db::update(&db).await.unwrap();
    settings::set(&db, "still", "works").await.unwrap();
    assert_eq!(settings::get(&db, "still").await.unwrap(), Some("works".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn several_servers_can_start_together() {
    let db = testing::empty().await;
    let starts = (0..8).map(|_| {
        let db = db.clone();
        tokio::spawn(async move { raff_db::update(&db).await })
    });
    for start in starts.collect::<Vec<_>>() {
        start.await.unwrap().unwrap();
    }
}

/// The version before must still work with the new tables, so nothing it uses may go away.
/// First stop using it, and one version later remove it with `-- not used since <version>`.
#[test]
fn no_step_gets_in_the_way_of_the_version_before() {
    let removes = ["drop ", "rename ", "alter column", "truncate ", "delete from"];
    for step in updates().iter() {
        for line in step.sql.as_str().to_lowercase().lines() {
            let (sql, note) = line.split_once("--").unwrap_or((line, ""));
            let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ") + " ";
            let removes = removes.iter().any(|word| sql.contains(word));
            assert!(!removes || note.contains("not used since"), "removes something: {line}");
            let demands = sql.contains("add ") && sql.contains("not null");
            assert!(!demands || sql.contains("default"), "the old version cannot fill it: {line}");
        }
    }
}
