//! Links that let somebody in who has no password yet, or who forgot it.

use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use uuid::Uuid;

pub struct Invited {
    pub person: Uuid,
    pub name: String,
    pub email: String,
}

/// Makes a link that works for a week. The one before stops working.
pub async fn make(db: impl PgExecutor<'_>, person: Uuid, key_hash: &[u8]) -> Result<()> {
    query!(
        "insert into invitations (person_id, key_hash, expires_at)
         values ($1, $2, now() + interval '7 days')
         on conflict (person_id) do update
           set key_hash = excluded.key_hash, expires_at = excluded.expires_at",
        person,
        key_hash
    )
    .execute(db)
    .await
    .map(drop)
}

/// Whose link is this? Nothing if it is too old, or the person is switched off.
pub async fn find(db: impl PgExecutor<'_>, key_hash: &[u8]) -> Result<Option<Invited>> {
    query_as!(
        Invited,
        "select p.id as person, p.name, p.email
         from invitations i
         join people p on p.id = i.person_id
         where i.key_hash = $1 and i.expires_at > now() and p.disabled_at is null",
        key_hash
    )
    .fetch_optional(db)
    .await
}

/// Uses a link up, only in time. Of two that try at the same moment, one gets a yes.
pub async fn use_up(db: impl PgExecutor<'_>, key_hash: &[u8]) -> Result<bool> {
    let done =
        query!("delete from invitations where key_hash = $1 and expires_at > now()", key_hash);
    Ok(done.execute(db).await?.rows_affected() == 1)
}

pub async fn remove(db: impl PgExecutor<'_>, person: Uuid) -> Result<()> {
    query!("delete from invitations where person_id = $1", person).execute(db).await.map(drop)
}

/// Does this person have a link that still works?
pub async fn is_open(db: impl PgExecutor<'_>, person: Uuid) -> Result<bool> {
    query_scalar!(
        r#"select exists (
             select from invitations where person_id = $1 and expires_at > now()
           ) as "is!""#,
        person
    )
    .fetch_one(db)
    .await
}

pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from invitations where expires_at < now()").execute(db).await.map(drop)
}
