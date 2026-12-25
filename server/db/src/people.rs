//! People.

use sqlx::{PgExecutor, Result, query_scalar};
use uuid::Uuid;

/// Adds a person. Fails if the email is taken.
pub async fn add(db: impl PgExecutor<'_>, name: &str, email: &str, is_admin: bool) -> Result<Uuid> {
    query_scalar!(
        "insert into people (name, email, is_admin) values ($1, $2, $3) returning id",
        name,
        email,
        is_admin
    )
    .fetch_one(db)
    .await
}
