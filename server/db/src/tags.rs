//! Tags: everybody's own words on files and folders. Nobody else sees them.

use serde::Serialize;
use sqlx::{Error, PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema)]
pub struct Tag {
    pub id: Uuid,
    pub name: String,
}

/// All of this person, by name.
pub async fn list(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Tag>> {
    query_as!(
        Tag,
        "select id, name from tags where person_id = $1 order by name collate by_name, id",
        person
    )
    .fetch_all(db)
    .await
}

/// If there is one with this name already, it is that one. Nothing if there are too many.
pub async fn add(
    db: impl PgExecutor<'_>,
    person: Uuid,
    name: &str,
    most: i64,
) -> Result<Option<Uuid>> {
    query_scalar!(
        "insert into tags (person_id, name)
         select $1, $2 where (select count(*) from tags where person_id = $1) < $3
           or exists (select from tags where person_id = $1 and lower(name) = lower($2))
         on conflict (person_id, lower(name)) do update set name = tags.name
         returning id",
        person,
        name,
        most
    )
    .fetch_optional(db)
    .await
}

#[derive(Debug, PartialEq, Eq)]
pub enum Renamed {
    Yes,
    Gone,
    /// Another one has this name.
    Taken,
}

pub async fn rename(
    db: impl PgExecutor<'_>,
    person: Uuid,
    tag: Uuid,
    name: &str,
) -> Result<Renamed> {
    let done =
        query!("update tags set name = $3 where id = $2 and person_id = $1", person, tag, name);
    match done.execute(db).await {
        Ok(done) if done.rows_affected() == 1 => Ok(Renamed::Yes),
        Ok(_) => Ok(Renamed::Gone),
        Err(Error::Database(e)) if e.is_unique_violation() => Ok(Renamed::Taken),
        Err(error) => Err(error),
    }
}

/// Takes it off everything. The files stay as they are.
pub async fn remove(db: impl PgExecutor<'_>, person: Uuid, tag: Uuid) -> Result<()> {
    query!("delete from tags where id = $2 and person_id = $1", person, tag)
        .execute(db)
        .await
        .map(drop)
}

/// Says whether it was not there before. Nothing if this person has no such tag.
pub async fn put_on(
    db: impl PgExecutor<'_>,
    person: Uuid,
    tag: Uuid,
    node: Uuid,
) -> Result<Option<bool>> {
    query_scalar!(
        r#"insert into node_tags as n (person_id, node_id, tag_id)
         select person_id, $3, id from tags where id = $2 and person_id = $1
         on conflict (person_id, node_id, tag_id) do update set at = n.at
         returning xmax = 0 as "is_new!""#,
        person,
        tag,
        node
    )
    .fetch_optional(db)
    .await
}

pub async fn take_off(db: impl PgExecutor<'_>, person: Uuid, tag: Uuid, node: Uuid) -> Result<()> {
    query!(
        "delete from node_tags where person_id = $1 and tag_id = $2 and node_id = $3",
        person,
        tag,
        node
    )
    .execute(db)
    .await
    .map(drop)
}

/// Everything with this tag that this person may open, the last one first.
pub async fn with(db: impl PgExecutor<'_>, person: Uuid, tag: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!(
        "select node_id from (
           select node_id from node_tags where tag_id = $2 and person_id = $1
           order by at desc, node_id offset 0
         ) tagged
         where access_of($1, node_id) is not null limit 1000",
        person,
        tag
    )
    .fetch_all(db)
    .await
}
