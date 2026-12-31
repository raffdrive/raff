//! Of which files Raff knows already what they are about.

use sqlx::{PgExecutor, Result, query_as, query_scalar};
use uuid::Uuid;

use crate::{Db, settings};

const NAME: &str = "learning";
/// So many bytes of a file count for the time that it takes: at least one piece of a text, and at most
/// all those that the helper learns, see its pieces.rs.
const LEAST: i64 = 900;
const MOST: i64 = 200 * LEAST;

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
    bytes: i64,
    /// This model said it before: about the same bytes in another drive, or before a restore.
    pub about: Option<Vec<u8>>,
}

impl Unlearned {
    pub fn work(&self) -> i64 {
        self.bytes.clamp(LEAST, MOST)
    }
}

/// What is not learned yet.
#[derive(Debug, Clone, Copy)]
pub struct Left {
    pub files: i64,
    pub work: i64,
}

/// Some of the newest ones. What is known goes first, and then the small ones: a long table can take a
/// minute, and a letter that came right after it would wait for all of it.
pub async fn next(db: impl PgExecutor<'_>, model: &str) -> Result<Vec<Unlearned>> {
    query_as!(
        Unlearned,
        r#"select c.id, c.drive_id as drive, c.hash, c.bytes, m.about as "about?"
           from (
             select id, drive_id, hash, bytes from contents where looked = 'done' and not is_learned
             order by id desc limit 200
           ) c left join meanings m on m.hash = c.hash and m.model = $1
           order by m.about is null, c.bytes, c.id desc"#,
        model
    )
    .fetch_all(db)
    .await
}

pub async fn is_waiting(db: impl PgExecutor<'_>) -> Result<bool> {
    let one = query_scalar!(
        "select id from contents where looked = 'done' and not is_learned order by id limit 1"
    );
    one.fetch_optional(db).await.map(|one| one.is_some())
}

/// So many are left, and so much work. After a million, nobody counts any more.
pub async fn left(db: impl PgExecutor<'_>) -> Result<Left> {
    query_as!(
        Left,
        r#"select count(*) as "files!",
             coalesce(sum(greatest($1, least($2, bytes))), 0)::bigint as "work!"
           from (
             select bytes from contents where looked = 'done' and not is_learned
             order by id limit 1000000
           ) waiting"#,
        LEAST,
        MOST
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

/// Keeps what they are about, and says which of them are still there.
pub async fn done(
    db: impl PgExecutor<'_>,
    model: &str,
    learned: &[(i64, Vec<u8>)],
) -> Result<Vec<i64>> {
    let (ids, about): (Vec<_>, Vec<_>) = learned.iter().cloned().unzip();
    query_scalar!(
        r#"with held as (
             select id from contents where id = any($1) order by drive_id, hash for update
           ), done as (
             update contents set is_learned = true
             where id = any(array(select id from held)) and looked = 'done' returning id, hash
           ), kept as (
             insert into meanings (hash, model, about)
             select distinct on (done.hash) done.hash, $3, l.about
             from done join unnest($1::bigint[], $2::bytea[]) l (id, about) on l.id = done.id
             where l.about <> '' order by done.hash
             on conflict (hash) do update set model = excluded.model, about = excluded.about
               where meanings.model <> excluded.model
           )
           select id as "id!" from done"#,
        &ids,
        &about,
        model
    )
    .fetch_all(db)
    .await
}

/// The search lost its copy. Some at a time, so nobody has to wait for this. Whoever reads a scan says by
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
