//! Logging in the phone app. The app opens our website in the browser of the phone, so every way to
//! log in works there without a line in the app. Somebody who is logged in there lets the app in:
//! the browser hands it a code, and the app changes that into a key of its own.
//!
//! Another app could catch the code. It is worth nothing alone: the app made up a secret, and told
//! the browser only its fingerprint. This is how OAuth does it for apps (PKCE).

use axkit::prelude::*;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use raff_core::key;
use raff_db::sessions::{self, Kind};
use raff_db::{Db, actions, login_steps, news, people};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::{Client, LoggedIn};
use crate::limits::Limits;
use crate::step::{Step, too_late};

/// An app that may come in, once.
#[derive(Serialize, Deserialize)]
pub struct Allowed {
    person: Uuid,
    /// The browser that let it in.
    session: Uuid,
    /// The fingerprint of the secret that only this app knows.
    secret: [u8; 32],
    name: String,
}

#[derive(Deserialize, ToSchema)]
struct LetIn {
    /// The SHA-256 of the app's secret, as 43 letters (base64url).
    secret: String,
    /// What the phone is called, for the list of devices.
    name: String,
}

#[derive(Serialize, ToSchema)]
struct Code {
    code: String,
}

/// Lets the app on this phone in, as the person who is logged in here.
#[post("/api/app/let-in")]
async fn let_in(
    State(db): State<Db>,
    me: LoggedIn,
    Json(LetIn { secret, name }): Json<LetIn>,
) -> ApiResult<Json<Code>> {
    let secret = fingerprint(&secret)?;
    let name: String = name.chars().filter(|letter| !letter.is_control()).take(100).collect();
    let name = if name.trim().is_empty() { "Phone".into() } else { name.trim().into() };
    let code = key::new()?;
    let allowed = Allowed { person: me.session.person, session: me.session.id, secret, name };
    login_steps::start(&db, &key::fingerprint(&code), Step::App(allowed)).await?;
    Ok(Json(Code { code }))
}

fn fingerprint(secret: &str) -> ApiResult<[u8; 32]> {
    let secret = BASE64_URL_SAFE_NO_PAD.decode(secret).ok().and_then(|bits| bits.try_into().ok());
    secret.ok_or_else(|| ApiError::bad_request("This secret is not a SHA-256."))
}

#[derive(Deserialize, ToSchema)]
struct ComeIn {
    code: String,
    secret: String,
}

#[derive(Serialize, ToSchema)]
struct DeviceKey {
    /// The app sends it with everything: `Authorization: Bearer …`.
    key: String,
}

/// The app comes in with the code from the browser and its own secret.
#[post("/api/app/login")]
async fn come_in(
    State(db): State<Db>,
    State(limits): State<Limits>,
    client: Client,
    Json(ComeIn { code, secret }): Json<ComeIn>,
) -> ApiResult<Json<DeviceKey>> {
    limits.one_more_visit(client.ip)?;
    let mut tx = db.begin().await?;
    let step = login_steps::take(&mut *tx, &key::fingerprint(&code)).await?;
    let Some(Step::App(allowed)) = step else { return Err(too_late()) };
    if key::fingerprint(&secret) != allowed.secret {
        // Whoever has only the code cannot try again either.
        tx.commit().await?;
        return Err(too_late());
    }
    // The browser may have been logged out in the meantime, or the whole person.
    let is_active = people::lock(&mut *tx, allowed.person).await?;
    let method = sessions::method(&mut *tx, allowed.session).await?;
    let Some(method) = method.filter(|_| is_active) else { return Err(too_late()) };
    let kind = if client.user_agent.contains("iPhone") { Kind::Iphone } else { Kind::Android };
    let key = key::new()?;
    let new = sessions::New {
        person: allowed.person,
        key_hash: &key::fingerprint(&key),
        kind,
        method,
        // Changing how one logs in stays in the browser.
        is_fresh: false,
        name: &allowed.name,
        user_agent: &client.user_agent,
        ip: client.ip,
    };
    let session = sessions::start(&mut *tx, new).await?;
    let who =
        actions::Who { person: Some(allowed.person), session: Some(session), ip: Some(client.ip) };
    people::reads(&mut *tx, allowed.person, client.language.name()).await?;
    news::new_device(&mut *tx, allowed.person, session, &allowed.name, client.ip).await?;
    let detail = json!({ "device": allowed.name, "method": method });
    actions::add(&mut *tx, who, actions::What::Login, detail).await?;
    tx.commit().await?;
    Ok(Json(DeviceKey { key }))
}

/// Whoever just proved in this browser who they are.
#[derive(Serialize, Deserialize)]
pub struct Proof {
    person: Uuid,
    /// The browser.
    session: Uuid,
    secret: [u8; 32],
}

#[derive(Deserialize, ToSchema)]
struct Prove {
    /// The same as for a login.
    secret: String,
}

/// The app wants to do something important, and has no way of its own to ask who holds the phone.
#[post("/api/app/prove")]
async fn prove(
    State(db): State<Db>,
    me: LoggedIn,
    Json(Prove { secret }): Json<Prove>,
) -> ApiResult<Json<Code>> {
    me.must_be_confirmed()?;
    let secret = fingerprint(&secret)?;
    let proof = Proof { person: me.session.person, session: me.session.id, secret };
    let code = key::new()?;
    login_steps::start(&db, &key::fingerprint(&code), Step::Proof(proof)).await?;
    Ok(Json(Code { code }))
}

/// The app is back with the proof from the browser. It has to be the same person.
#[post("/api/app/proved")]
async fn proved(
    State(db): State<Db>,
    me: LoggedIn,
    Json(ComeIn { code, secret }): Json<ComeIn>,
) -> ApiResult<StatusCode> {
    let step = login_steps::take(&db, &key::fingerprint(&code)).await?;
    let Some(Step::Proof(proof)) = step else { return Err(too_late()) };
    if key::fingerprint(&secret) != proof.secret {
        return Err(too_late());
    }
    if proof.person != me.session.person {
        return Err(ApiError::forbidden("Somebody else is logged in in the browser."));
    }
    // Since when, says the browser. Otherwise the app and the browser could go on like this for ever.
    if !sessions::confirm_like(&db, me.session.id, proof.session).await? {
        return Err(too_late());
    }
    Ok(StatusCode::NO_CONTENT)
}
