//! Whoever changes several contents takes them in the same order as everybody else. If not, two wait
//! for each other until Postgres stops one of them, and somebody sees an error for no reason.

use std::time::Duration;

use raff_db::cleaning::{self, OnDisk};
use raff_db::looking::{self, Seen};
use raff_db::{Db, Error, testing};
use tokio::time::{sleep, timeout};

/// The order is the hash. By their ID it is the other way round.
const TWO: &str = "
    insert into people (name, email) values ('Sam', 'sam@example.com');
    insert into drives (person_id) select id from people;
    insert into stored_files (path, saved_at) values ('x', now());
    insert into contents (drive_id, hash, bytes, stored_file_id, looked)
      select d.id, repeat(letter, 32)::bytea, 1, s.id, 'failed' from drives d, stored_files s, unnest('{b,a}'::text[]) letter;
";

/// Everything that changes both of them.
const JOBS: [&str; 5] = ["looked", "try again", "all again", "damaged", "checked"];

async fn run(job: &str, db: &Db, both: &[i64]) -> Result<(), Error> {
    match job {
        "looked" => {
            let seen: Vec<_> = both.iter().map(|&id| Seen { id, ..Seen::default() }).collect();
            looking::done(&mut *db.acquire().await?, &seen).await
        }
        "try again" => looking::try_again(db).await,
        "all again" => looking::all_again(db).await,
        "damaged" => {
            let on_disk = |&id| OnDisk {
                id,
                stored: 1,
                path: "x".into(),
                hash: vec![],
                bytes: 1,
                position: 0,
            };
            let both: Vec<_> = both.iter().map(on_disk).collect();
            cleaning::damaged(db, &both.iter().collect::<Vec<_>>()).await
        }
        _ => cleaning::checked(db, 1, both).await,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_waits_for_each_other() {
    for job in JOBS {
        let db = testing::ready().await;
        sqlx::raw_sql(TWO).execute(&db).await.unwrap();
        let ids = "select id from contents order by id";
        let both: Vec<i64> = sqlx::query_scalar(ids).fetch_all(&db).await.unwrap();

        let mut other = db.begin().await.unwrap();
        let first = "select from contents where hash = repeat('a', 32)::bytea for update";
        sqlx::query(first).execute(&mut *other).await.unwrap();
        let running = tokio::spawn({
            let db = db.clone();
            async move { run(job, &db, &both).await }
        });
        let waiting = "select count(*) from pg_stat_activity
                       where datname = current_database() and wait_event_type = 'Lock'";
        let wait = async {
            while testing::count(&db, waiting).await == 0 {
                sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(Duration::from_secs(10), wait).await.expect(job);
        let second = "select from contents where hash = repeat('b', 32)::bytea for update nowait";
        assert!(sqlx::query(second).execute(&mut *other).await.is_ok(), "{job} has the second one");
        other.rollback().await.unwrap();
        running.await.unwrap().unwrap();
    }
}
