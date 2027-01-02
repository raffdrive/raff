//! Groups of people. Whatever opens for a group opens for everybody in it.

use serde::Serialize;
use sqlx::{Error, PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    /// How many people are in it.
    pub people: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Member {
    pub id: Uuid,
    pub name: String,
    pub email: String,
}

/// All groups by name, at most 1000.
pub async fn list(db: impl PgExecutor<'_>) -> Result<Vec<Group>> {
    query_as!(
        Group,
        r#"select id, name,
             (select count(*) from group_members m where m.group_id = g.id) as "people!"
           from groups g order by lower(name) limit 1000"#
    )
    .fetch_all(db)
    .await
}

/// Nothing if there is a group with this name already.
pub async fn add(db: impl PgExecutor<'_>, name: &str) -> Result<Option<Uuid>> {
    query_scalar!("insert into groups (name) values ($1) on conflict do nothing returning id", name)
        .fetch_optional(db)
        .await
}

/// Big and small letters are the same.
pub async fn find(db: impl PgExecutor<'_>, name: &str) -> Result<Option<Uuid>> {
    query_scalar!("select id from groups where lower(name) = lower($1)", name)
        .fetch_optional(db)
        .await
}

pub async fn name(db: impl PgExecutor<'_>, id: Uuid) -> Result<Option<String>> {
    query_scalar!("select name from groups where id = $1", id).fetch_optional(db).await
}

/// False if another group has this name already.
pub async fn rename(db: impl PgExecutor<'_>, id: Uuid, name: &str) -> Result<bool> {
    match query!("update groups set name = $2 where id = $1", id, name).execute(db).await {
        Err(Error::Database(e)) if e.is_unique_violation() => Ok(false),
        done => done.map(|_| true),
    }
}

/// What was open for this group closes for everybody in it.
pub async fn remove(db: impl PgExecutor<'_>, id: Uuid) -> Result<()> {
    query!("delete from groups where id = $1", id).execute(db).await.map(drop)
}

/// Everybody in it, at most 10,000.
pub async fn members(db: impl PgExecutor<'_>, id: Uuid) -> Result<Vec<Member>> {
    query_as!(
        Member,
        "select p.id, p.name, p.email from group_members m join people p on p.id = m.person_id
         where m.group_id = $1 order by p.name collate by_name, p.id limit 10000",
        id
    )
    .fetch_all(db)
    .await
}

/// False if there is no such person.
pub async fn add_member(db: impl PgExecutor<'_>, id: Uuid, person: Uuid) -> Result<bool> {
    let done = query!(
        "insert into group_members (group_id, person_id) values ($1, $2) on conflict do nothing",
        id,
        person
    );
    match done.execute(db).await {
        Err(Error::Database(e)) if e.is_foreign_key_violation() => Ok(false),
        done => done.map(|_| true),
    }
}

pub async fn remove_member(db: impl PgExecutor<'_>, id: Uuid, person: Uuid) -> Result<()> {
    query!("delete from group_members where group_id = $1 and person_id = $2", id, person)
        .execute(db)
        .await
        .map(drop)
}
