//! Setting up a new Raff, and logging in with a password.

use std::sync::Arc;

use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::{key, password};
use raff_db::sessions::{self, Session};
use raff_db::{
    Db, PgConnection, PgExecutor, actions, codes, drives, passkeys, people, settings, sso,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::{API, Admin, Client, LoggedIn, Proof, log_in, only_sso, renew};
use crate::env;
use crate::limits::Limits;
use crate::scanning::Scanning;
use crate::step::{self, Step};

/// Settings that Raff writes when it is set up.
const SET_UP: &str = "set_up";
const ADDRESS: &str = "address";

/// Shown in the log of a new Raff. So only its owner can set it up, and not the first stranger.
#[derive(Clone)]
pub struct SetupCode(pub Arc<str>);

impl SetupCode {
    pub fn check(&self, limits: &Limits, client: &Client, typed: &str) -> ApiResult<()> {
        limits.one_more_try(client.ip, "setup")?;
        // Fingerprints, so the time it takes does not tell how much of it was right.
        let is_right =
            key::fingerprint(&key::typed(&self.0)) == key::fingerprint(&key::typed(typed));
        let wrong = || ApiError::forbidden("This setup code is wrong.");
        is_right.then_some(()).ok_or_else(wrong)
    }
}

pub async fn is_set_up(db: &Db) -> Result<bool, raff_db::Error> {
    Ok(settings::get::<bool>(db, SET_UP).await?.is_some())
}

/// Where people reach this Raff, such as `https://files.example.com`.
pub async fn address(db: impl PgExecutor<'_>) -> ApiResult<String> {
    let address = settings::get(db, ADDRESS).await?;
    address.ok_or_else(|| ApiError::internal("the address of this Raff is missing"))
}

#[derive(Serialize, ToSchema)]
struct Address {
    address: String,
    /// What public links begin with, if an environment variable gives them an address of their own.
    links: Option<String>,
}

/// Where people reach this Raff. Links, SSO and passkeys need it.
#[get("/api/admin/address")]
async fn get_address(
    State(db): State<Db>,
    State(links): State<env::Links>,
    _: Admin,
) -> ApiResult<Json<Address>> {
    Ok(Json(Address { address: address(&db).await?, links: links.address }))
}

/// From now on people reach Raff at the address where this admin has it open.
#[put("/api/admin/address")]
async fn move_here(State(db): State<Db>, Admin(me): Admin) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let address = origin(&me.client)?;
    let mut tx = db.begin().await?;
    settings::set(&mut *tx, ADDRESS, address).await?;
    let detail = json!({ "address": address });
    actions::add(&mut *tx, me.who(), actions::What::AddressChanged, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn origin(client: &Client) -> ApiResult<&str> {
    client.origin.as_deref().ok_or_else(|| ApiError::bad_request("Please use a browser."))
}

/// What the website needs to know first.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Start {
    /// What this server can do, for apps. A newer one may need more.
    api: u32,
    /// If not, this Raff is new and wants its first person.
    is_set_up: bool,
    me: Option<Me>,
    /// The other ways to log in.
    sso: Vec<sso::SsoButton>,
    /// They are the only ways: no password, code or passkey counts.
    only_sso: bool,
    /// A new file is checked for viruses. Until then only who uploaded it can open it.
    scans_files: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Me {
    id: Uuid,
    name: String,
    email: String,
    is_admin: bool,
    /// The top folder of my own drive.
    folder: Uuid,
}

/// The first question of the website: is somebody logged in?
#[get("/api/start", ok = Start)]
async fn start(
    State(db): State<Db>,
    State(scanning): State<Scanning>,
    me: Result<LoggedIn, ApiError>,
    client: Client,
    jar: CookieJar,
) -> ApiResult<(CookieJar, Json<Start>)> {
    let me = match me {
        Ok(me) => Some(me.session),
        Err(error) if error.status == StatusCode::UNAUTHORIZED => None,
        Err(error) => return Err(error),
    };
    let me = match me {
        None => None,
        Some(Session { person: id, name, email, is_admin, .. }) => {
            let folder = drives::home(&db, id).await?;
            Some(Me { id, name, email, is_admin, folder })
        }
    };
    let is_set_up = me.is_some() || is_set_up(&db).await?;
    let jar = if me.is_some() { renew(jar, &client) } else { jar };
    let (sso, only_sso) = (sso::buttons(&db).await?, sso::is_only(&db).await?);
    let scans_files = scanning.scanner.is_some();
    Ok((jar, Json(Start { api: API, is_set_up, me, sso, only_sso, scans_files })))
}

#[derive(Deserialize, ToSchema)]
struct Setup {
    /// From the log of the server.
    code: String,
    name: String,
    email: String,
    password: String,
}

/// Creates the first person, an admin, and logs them in. Works only once.
#[post("/api/setup")]
async fn setup(
    State(db): State<Db>,
    State(code): State<SetupCode>,
    State(limits): State<Limits>,
    client: Client,
    jar: CookieJar,
    Json(new): Json<Setup>,
) -> ApiResult<CookieJar> {
    code.check(&limits, &client, &new.code)?;
    let (name, email) = (checked_name(&new.name)?, checked_email(&new.email)?);
    let hash = new_password(new.password).await?;

    let mut tx = db.begin().await?;
    let person = first_person(&mut tx, &client, origin(&client)?, name, email).await?;
    let person = person.ok_or_else(|| ApiError::conflict("This server is already set up."))?;
    people::change_password(&mut *tx, person, None, &hash).await?;
    let proof = Proof::Password { hash: key::fingerprint(&hash), with_code: false };
    log_in(tx, jar, &client, person, proof).await
}

/// The first person of a new Raff, an admin. Nothing if there is one already.
pub async fn first_person(
    tx: &mut PgConnection,
    client: &Client,
    address: &str,
    name: &str,
    email: &str,
) -> ApiResult<Option<Uuid>> {
    if !settings::set_once(&mut *tx, SET_UP, true).await? {
        return Ok(None);
    }
    settings::set(&mut *tx, ADDRESS, address).await?;
    let person = people::add(&mut *tx, name, email, true).await?;
    let who = actions::Who { person, session: None, ip: Some(client.ip) };
    actions::add(tx, who, actions::What::Setup, json!({})).await?;
    Ok(person)
}

#[derive(Deserialize, ToSchema)]
struct Login {
    email: String,
    password: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct HalfWay {
    /// Not logged in yet: an authenticator code has to follow.
    needs_code: bool,
}

/// Logs this device in with a password.
#[post("/api/login", ok = HalfWay)]
async fn login(
    State(db): State<Db>,
    State(limits): State<Limits>,
    client: Client,
    jar: CookieJar,
    Json(login): Json<Login>,
) -> ApiResult<(CookieJar, Json<HalfWay>)> {
    if sso::is_only(&db).await? {
        return Err(only_sso()); // before a right password could sound different from a wrong one
    }
    let email = login.email.trim().to_lowercase();
    limits.one_more_try(client.ip, &format!("login {email}"))?;
    let found = match checked_email(&email) {
        Ok(email) => people::login(&db, email).await?,
        Err(_) => None,
    };
    let needs_code = found.as_ref().is_some_and(|f| f.has_codes);
    let (person, hash) = found.map(|f| (f.person, f.password_hash)).unzip();
    let hash = hash.flatten();
    let password = key::fingerprint(hash.as_deref().unwrap_or_default());
    let is_right = password::is_right(login.password, hash).await.ok_or_else(busy)?;
    match person {
        Some(person) if is_right => {
            let jar = if needs_code {
                let step = Step::Code { person, password };
                step::start(&db, jar, &client, key::new()?, step).await?
            } else {
                let proof = Proof::Password { hash: password, with_code: false };
                log_in(db.begin().await?, jar, &client, person, proof).await?
            };
            Ok((jar, Json(HalfWay { needs_code })))
        }
        _ => {
            if person.is_some() {
                // Nobody waits for this, or the time would tell that this email exists.
                tokio::spawn(async move {
                    let who = actions::Who { person, session: None, ip: Some(client.ip) };
                    let done = actions::add(&db, who, actions::What::LoginFailed, json!({})).await;
                    done.inspect_err(|error| tracing::error!(%error, "a failed login is missing"))
                });
            }
            Err(ApiError::forbidden("The email or the password is wrong."))
        }
    }
}

#[derive(Deserialize, ToSchema)]
struct NewPassword {
    /// Not needed if there was none, for example because they only used SSO.
    #[serde(default)]
    old: String,
    new: String,
}

/// Changes my password and logs out all my other devices.
#[put("/api/me/password")]
async fn change_password(
    State(db): State<Db>,
    State(limits): State<Limits>,
    me: LoggedIn,
    Json(passwords): Json<NewPassword>,
) -> ApiResult<StatusCode> {
    let person = me.session.person;
    limits.one_more_try(me.client.ip, &format!("password {person}"))?;
    let old = people::password_hash(&db, person).await?;
    if old.is_none() {
        me.must_be_confirmed()?;
    } else if !password::is_right(passwords.old, old.clone()).await.ok_or_else(busy)? {
        return Err(ApiError::forbidden("The old password is wrong."));
    }
    let new = new_password(passwords.new).await?;

    // Checking took a moment. If the old password is gone by now, nothing changes.
    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    if !people::change_password(&mut *tx, person, old.as_deref(), &new).await? {
        return Err(ApiError::conflict("Your password was changed just now. Please try again."));
    }
    sessions::confirm(&mut *tx, me.session.id).await?;
    sessions::end_others(&mut *tx, person, me.session.id).await?;
    actions::add(&mut *tx, me.who(), actions::What::PasswordChanged, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Ways {
    has_password: bool,
    /// They type an authenticator code after the password.
    has_codes: bool,
    recovery_codes_left: i64,
    passkeys: Vec<passkeys::Passkey>,
    /// The IDs of the connected SSOs.
    sso: Vec<Uuid>,
}

/// How I can log in.
#[get("/api/me/ways")]
async fn ways(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Ways>> {
    let person = me.session.person;
    Ok(Json(Ways {
        has_password: people::password_hash(&db, person).await?.is_some(),
        has_codes: codes::secret(&db, person).await?.is_some(),
        recovery_codes_left: codes::recovery_left(&db, person).await?,
        passkeys: passkeys::list(&db, person).await?,
        sso: sso::of_person(&db, person).await?,
    }))
}

#[derive(Deserialize, ToSchema)]
struct Confirm {
    password: String,
}

/// Proves again who I am, before something important. Lasts ten minutes.
#[post("/api/confirm")]
async fn confirm(
    State(db): State<Db>,
    State(limits): State<Limits>,
    me: LoggedIn,
    Json(Confirm { password }): Json<Confirm>,
) -> ApiResult<StatusCode> {
    let person = me.session.person;
    limits.one_more_try(me.client.ip, &format!("password {person}"))?;
    let hash = people::password_hash(&db, person).await?;
    if !password::is_right(password, hash).await.ok_or_else(busy)? {
        return Err(ApiError::forbidden("The password is wrong."));
    }
    sessions::confirm(&db, me.session.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn busy() -> ApiError {
    ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "Many people log in right now. Try again.")
}

pub async fn new_password(password: String) -> ApiResult<String> {
    match password::problem(&password) {
        Some(problem) => Err(ApiError::bad_request(problem)),
        None => password::hash(password).await.ok_or_else(busy),
    }
}

pub fn checked_name(name: &str) -> ApiResult<&str> {
    let name = name.trim();
    let fits = (1..=200).contains(&name.chars().count()) && !name.contains(char::is_control);
    fits.then_some(name).ok_or_else(|| ApiError::bad_request("Please type a name."))
}

/// Only a rough look. Whether an email really works, only a sent message can tell.
pub fn checked_email(email: &str) -> ApiResult<&str> {
    let email = email.trim();
    let looks_right = email.len() <= 254
        && !email.contains(|c: char| c.is_whitespace() || c.is_control())
        && email.split_once('@').is_some_and(|(name, at)| !name.is_empty() && !at.is_empty());
    looks_right.then_some(email).ok_or_else(|| ApiError::bad_request("This email looks wrong."))
}
