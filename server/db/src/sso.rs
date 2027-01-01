//! Logging in through the SSO of a company or a home.

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::settings;

/// What talking to an SSO needs.
pub struct Provider {
    pub id: Uuid,
    pub name: String,
    pub issuer: String,
    pub client_id: String,
    /// Locked, see the vault. Empty if the SSO gave us none.
    pub client_secret: Vec<u8>,
    pub new_people: bool,
}

/// For the login page.
#[derive(Serialize, ToSchema)]
pub struct SsoButton {
    pub id: Uuid,
    pub name: String,
}

/// For admins.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SsoDetails {
    pub id: Uuid,
    pub name: String,
    /// Its address.
    pub issuer: String,
    pub client_id: String,
    /// An app can be newer than its Raff, and an older Raff does not say this.
    pub has_secret: Option<bool>,
    /// Whoever can log in there may use Raff, without an invitation.
    pub new_people: bool,
    pub is_on: bool,
    /// How many people use it.
    pub people: i64,
}

pub struct Save<'a> {
    pub issuer: &'a str,
    pub name: &'a str,
    pub client_id: &'a str,
    /// Nothing if the old one stays, and an empty one if the SSO gave us none.
    pub client_secret: Option<&'a [u8]>,
    pub new_people: bool,
    pub is_on: bool,
}

/// Who somebody from an SSO is at Raff.
pub struct Known {
    pub person: Uuid,
    pub is_disabled: bool,
}

/// The one with this ID, if it is on.
pub async fn find(db: impl PgExecutor<'_>, id: Uuid) -> Result<Option<Provider>> {
    query_as!(
        Provider,
        "select id, name, issuer, client_id, client_secret, new_people
         from sso_providers
         where id = $1 and disabled_at is null",
        id
    )
    .fetch_optional(db)
    .await
}

/// Those that are on, oldest first.
pub async fn buttons(db: impl PgExecutor<'_>) -> Result<Vec<SsoButton>> {
    query_as!(
        SsoButton,
        "select id, name from sso_providers where disabled_at is null order by created_at"
    )
    .fetch_all(db)
    .await
}

/// All of them, oldest first.
pub async fn list(db: impl PgExecutor<'_>) -> Result<Vec<SsoDetails>> {
    query_as!(
        SsoDetails,
        r#"select id, name, issuer, client_id, client_secret <> '' as has_secret, new_people,
             disabled_at is null as "is_on!",
             (select count(*) from sso_identities where provider_id = p.id) as "people!"
           from sso_providers p
           order by created_at"#
    )
    .fetch_all(db)
    .await
}

/// Adds an SSO, or changes the one with this address. False if a new one has no secret.
pub async fn save(db: impl PgExecutor<'_>, sso: Save<'_>) -> Result<bool> {
    let done = query!(
        "insert into sso_providers
           (issuer, name, client_id, client_secret, new_people, disabled_at)
         select $1, $2, $3, secret, $5, case when $6 then null else now() end
         from coalesce($4, (select client_secret from sso_providers where issuer = $1)) as secret
         where secret is not null
         on conflict (issuer) do update
           set name = excluded.name,
               client_id = excluded.client_id,
               client_secret = coalesce($4, sso_providers.client_secret),
               new_people = excluded.new_people,
               disabled_at = excluded.disabled_at",
        sso.issuer,
        sso.name,
        sso.client_id,
        sso.client_secret,
        sso.new_people,
        sso.is_on
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// What it was, for whoever removed it.
pub struct Removed {
    pub name: String,
    pub issuer: String,
}

/// Removes an SSO. Its people stay, but can no longer log in with it.
pub async fn remove(db: impl PgExecutor<'_>, id: Uuid) -> Result<Option<Removed>> {
    query_as!(Removed, "delete from sso_providers where id = $1 returning name, issuer", id)
        .fetch_optional(db)
        .await
}

/// Does nobody get in without an SSO? `people::can_log_in` asks for this too.
const ONLY: &str = "only_sso";

pub async fn is_only(db: impl PgExecutor<'_>) -> Result<bool> {
    Ok(settings::get(db, ONLY).await?.unwrap_or_default())
}

pub async fn set_only(db: impl PgExecutor<'_>, only: bool) -> Result<()> {
    settings::set(db, ONLY, only).await
}

pub async fn known(
    db: impl PgExecutor<'_>,
    provider: Uuid,
    subject: &str,
) -> Result<Option<Known>> {
    query_as!(
        Known,
        r#"select p.id as person, p.disabled_at is not null as "is_disabled!"
           from sso_identities i
           join people p on p.id = i.person_id
           where i.provider_id = $1 and i.subject = $2"#,
        provider,
        subject
    )
    .fetch_optional(db)
    .await
}

/// From now on this person can log in with this account of the SSO. False if it belongs to somebody
/// already.
pub async fn connect(
    db: impl PgExecutor<'_>,
    provider: Uuid,
    subject: &str,
    person: Uuid,
) -> Result<bool> {
    let done = query!(
        "insert into sso_identities (provider_id, subject, person_id) values ($1, $2, $3)
         on conflict do nothing",
        provider,
        subject,
        person
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// This person no longer logs in with this SSO. Says its name, or nothing if they never did.
pub async fn disconnect(
    db: impl PgExecutor<'_>,
    provider: Uuid,
    person: Uuid,
) -> Result<Option<String>> {
    // Somebody can have two accounts at the same SSO. Both go, and the name comes once.
    let names = query_scalar!(
        "delete from sso_identities i
         using sso_providers p
         where p.id = i.provider_id and i.provider_id = $1 and i.person_id = $2
         returning p.name",
        provider,
        person
    );
    Ok(names.fetch_all(db).await?.pop())
}

/// Which SSOs this person uses.
pub async fn of_person(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Uuid>> {
    query_scalar!("select distinct provider_id from sso_identities where person_id = $1", person)
        .fetch_all(db)
        .await
}
