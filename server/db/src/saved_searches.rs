//! Searches that somebody keeps under a name. Nobody else sees them.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema)]
pub struct SavedSearch {
    pub id: Uuid,
    pub name: String,
    /// What to put behind the `?` of a search, such as `text=boat&type=pdf`.
    pub filters: String,
}

/// All of this person, by name.
pub async fn list(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<SavedSearch>> {
    query_as!(
        SavedSearch,
        "select id, name, filters from saved_searches where person_id = $1
         order by name collate by_name, id",
        person
    )
    .fetch_all(db)
    .await
}

/// Nothing if there are too many.
pub async fn add(
    db: impl PgExecutor<'_>,
    person: Uuid,
    name: &str,
    filters: &str,
    most: i64,
) -> Result<Option<Uuid>> {
    query_scalar!(
        "insert into saved_searches (person_id, name, filters)
         select $1, $2, $3 where (select count(*) from saved_searches where person_id = $1) < $4
         returning id",
        person,
        name,
        filters,
        most
    )
    .fetch_optional(db)
    .await
}

/// What is not given stays as it was. False if this person has no such search.
pub async fn change(
    db: impl PgExecutor<'_>,
    person: Uuid,
    id: Uuid,
    name: Option<&str>,
    filters: Option<&str>,
) -> Result<bool> {
    let done = query!(
        "update saved_searches set name = coalesce($3, name), filters = coalesce($4, filters)
         where id = $2 and person_id = $1",
        person,
        id,
        name,
        filters
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

pub async fn remove(db: impl PgExecutor<'_>, person: Uuid, id: Uuid) -> Result<()> {
    query!("delete from saved_searches where id = $2 and person_id = $1", person, id)
        .execute(db)
        .await
        .map(drop)
}
