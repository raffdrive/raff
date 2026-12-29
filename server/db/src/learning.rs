//! Of which files Raff knows already what they are about.

use sqlx::{PgExecutor, Result, query_as, query_scalar};
use uuid::Uuid;

use crate::{Db, settings};

const NAME: &str = "learning";

/// Does it learn at all, and find anything by that? Until an admin says no.
pub async fn is_on(db: impl PgExecutor<'_>) -> Result<bool> {
    settings::get(db, NAME).await.map(|is_on| is_on.unwrap_or(true))
}

pub async fn turn(db: impl PgExecutor<'_>, is_on: bool) -> Result<()> {
    settings::set(db, NAME, is_on).await
}

/// A content whose words are read, and nothing more.
#[derive(Debug, Clone)]
pub struct Unlearned {
    pub id: i64,
    pub drive: Uuid,
    pub hash: Vec<u8>,
}

/// One of the newest ones without these. A small one goes first: a long table can take a minute, and a
/// letter that came right after it would wait for all of it.
pub async fn next(db: impl PgExecutor<'_>, known: &[i64]) -> Result<Option<Unlearned>> {
    query_as!(
        Unlearned,
        "select id, drive_id as drive, hash from contents
         where id = any(array(
           select id from contents where looked = 'done' and not is_learned
           order by id desc limit 50 + cardinality($1::bigint[])
         )) and id <> all($1)
         order by bytes, id desc limit 1",
        known
    )
    .fetch_optional(db)
    .await
}

/// So many are left. After a million, nobody counts any more.
pub async fn left(db: impl PgExecutor<'_>) -> Result<i64> {
    query_scalar!(
        r#"select count(*) as "count!" from (
             select from contents where looked = 'done' and not is_learned order by id limit 1000000
           ) waiting"#
    )
    .fetch_one(db)
    .await
}

/// The same for these drives, up to 10,000.
pub async fn left_in(db: impl PgExecutor<'_>, drives: &[Uuid]) -> Result<i64> {
    query_scalar!(
        r#"select count(*) as "count!" from (
             select from contents
             where looked = 'done' and not is_learned and drive_id = any($1) limit 10000
           ) waiting"#,
        drives
    )
    .fetch_one(db)
    .await
}

/// Says which of them are still there.
pub async fn done(db: impl PgExecutor<'_>, ids: &[i64]) -> Result<Vec<i64>> {
    query_scalar!(
        "with held as (
           select id from contents where id = any($1) order by drive_id, hash for update
         )
         update contents set is_learned = true
         where id = any(array(select id from held)) and looked = 'done' returning id",
        ids
    )
    .fetch_all(db)
    .await
}

/// All of it is gone. Some at a time, so nobody has to wait for this. Whoever reads a scan says by
/// themselves that there is something to learn.
pub async fn all_again(db: &Db) -> Result<()> {
    let mut last = Some(0);
    while let Some(after) = last {
        let again = query_scalar!(
            "with part as (select id from contents where id > $1 order by id limit 5000), held as (
               select id from contents where id = any(array(select id from part)) and is_learned
                 and not may_have_writing and is_worth_learning(id)
               order by drive_id, hash
               for update
             ), again as (
               update contents set is_learned = false where id = any(array(select id from held))
             )
             select max(id) from part",
            after
        );
        last = again.fetch_one(db).await?;
    }
    Ok(())
}
