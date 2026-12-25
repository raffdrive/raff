//! Logging in with a finger, a face or a security key. A passkey proves two things at once, what
//! somebody has and who they are, so nobody asks for a code after it.

use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::{device, key};
use raff_db::{Db, actions, passkeys, people, sessions};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Url,
};
use webauthn_rs::{Webauthn, WebauthnBuilder};
use webauthn_rs_proto::ResidentKeyRequirement;

use crate::device::{Client, LoggedIn, Proof, log_in};
use crate::limits::Limits;
use crate::login::address;
use crate::step::{self, Step};

/// What we remember while the browser asks for a passkey.
#[derive(Serialize, Deserialize)]
pub struct Asked(DiscoverableAuthentication);

/// What we remember while the browser makes one.
#[derive(Serialize, Deserialize)]
pub struct Making {
    session: Uuid,
    state: PasskeyRegistration,
}

/// Passkeys belong to one address, so no other website can ask for them.
async fn webauthn(db: &Db, client: &Client) -> ApiResult<Webauthn> {
    let address = address(db).await?;
    let elsewhere = || ApiError::conflict(format!("Passkeys only work at {address}, with https."));
    let here = client.origin.as_ref() == Some(&address);
    let url = Url::parse(&address).ok().filter(|_| here).ok_or_else(elsewhere)?;
    let host = url.domain().ok_or_else(elsewhere)?;
    if url.scheme() != "https" && host != "localhost" {
        return Err(elsewhere());
    }
    Ok(WebauthnBuilder::new(host, &url)?.rp_name("Raff").build()?)
}

fn refused() -> ApiError {
    ApiError::forbidden("This passkey does not work here.")
}

/// Prepares a new passkey. The answer is for `navigator.credentials.create`.
#[post("/api/me/passkeys/new", ok = Value)]
async fn prepare_passkey(
    State(db): State<Db>,
    State(limits): State<Limits>,
    me: LoggedIn,
    jar: CookieJar,
) -> ApiResult<(CookieJar, Json<Value>)> {
    me.must_be_confirmed()?;
    limits.one_more_visit(me.client.ip)?;
    let session = me.session;
    let known = passkeys::credential_ids(&db, session.person).await?;
    let webauthn = webauthn(&db, &me.client).await?;
    let (mut options, state) = webauthn.start_passkey_registration(
        session.person,
        &session.email,
        &session.name,
        Some(known),
    )?;
    if let Some(wish) = &mut options.public_key.authenticator_selection {
        // It has to remember whose it is, because nobody types an email before using it.
        wish.resident_key = Some(ResidentKeyRequirement::Required);
        wish.require_resident_key = true;
    }
    let making = Step::NewPasskey(Making { session: session.id, state });
    let jar = step::start(&db, jar, &me.client, key::new()?, making).await?;
    Ok((jar, Json(serde_json::to_value(options)?)))
}

/// Saves the passkey that the browser made.
#[post("/api/me/passkeys")]
async fn save_passkey(
    State(db): State<Db>,
    me: LoggedIn,
    jar: CookieJar,
    Json(made): Json<Value>,
) -> ApiResult<CookieJar> {
    let (jar, Some((_, Step::NewPasskey(making)))) = step::take(&db, jar, &me.client).await? else {
        return Err(step::too_late());
    };
    if making.session != me.session.id {
        return Err(step::too_late());
    }
    let made: RegisterPublicKeyCredential = serde_json::from_value(made).map_err(|_| refused())?;
    let webauthn = webauthn(&db, &me.client).await?;
    let passkey = webauthn.finish_passkey_registration(&made, &making.state);
    let passkey = passkey.map_err(|_| refused())?;
    let name = device::name(&me.client.user_agent);
    let data = serde_json::to_value(&passkey)?;

    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    if !passkeys::add(&mut *tx, me.session.person, passkey.cred_id(), data, &name).await? {
        return Err(ApiError::conflict("This passkey exists already."));
    }
    let detail = json!({ "passkey": name });
    actions::add(&mut *tx, me.who(), actions::What::PasskeyAdded, detail).await?;
    tx.commit().await?;
    Ok(jar)
}

/// Removes one of my passkeys.
#[delete("/api/me/passkeys/{id}")]
async fn remove_passkey(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let person = me.session.person;
    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    let name = passkeys::remove(&mut *tx, person, id).await?;
    let name = name.ok_or_else(|| ApiError::not_found("This passkey does not exist."))?;
    if !people::can_log_in(&mut *tx, &[person]).await? {
        return Err(ApiError::conflict(
            "This is your only way in. Please choose a password first.",
        ));
    }
    let detail = json!({ "passkey": name });
    actions::add(&mut *tx, me.who(), actions::What::PasskeyRemoved, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Asks for a passkey. The answer is for `navigator.credentials.get`.
#[post("/api/login/passkey/ask", ok = Value)]
async fn ask_for_passkey(
    State(db): State<Db>,
    State(limits): State<Limits>,
    client: Client,
    jar: CookieJar,
) -> ApiResult<(CookieJar, Json<Value>)> {
    limits.one_more_visit(client.ip)?;
    let (options, state) = webauthn(&db, &client).await?.start_discoverable_authentication()?;
    let asked = Step::Passkey(Asked(state));
    let jar = step::start(&db, jar, &client, key::new()?, asked).await?;
    Ok((jar, Json(serde_json::to_value(options)?)))
}

/// Logs in with a passkey.
#[post("/api/login/passkey")]
async fn login_with_passkey(
    State(db): State<Db>,
    client: Client,
    jar: CookieJar,
    Json(shown): Json<Value>,
) -> ApiResult<CookieJar> {
    let (jar, person, passkey) = whose(&db, &client, jar, shown, None).await?;
    log_in(db.begin().await?, jar, &client, person, Proof::Passkey(passkey)).await
}

/// Proves again who I am, with a passkey.
#[post("/api/confirm/passkey")]
async fn confirm_with_passkey(
    State(db): State<Db>,
    me: LoggedIn,
    jar: CookieJar,
    Json(shown): Json<Value>,
) -> ApiResult<CookieJar> {
    let (jar, ..) = whose(&db, &me.client, jar, shown, Some(me.session.person)).await?;
    sessions::confirm(&db, me.session.id).await?;
    Ok(jar)
}

/// Whose passkey did the browser show, and which one? `only`: nobody else will do.
async fn whose(
    db: &Db,
    client: &Client,
    jar: CookieJar,
    shown: Value,
    only: Option<Uuid>,
) -> ApiResult<(CookieJar, Uuid, Uuid)> {
    let (jar, Some((_, Step::Passkey(Asked(state))))) = step::take(db, jar, client).await? else {
        return Err(step::too_late());
    };
    let shown: PublicKeyCredential = serde_json::from_value(shown).map_err(|_| refused())?;
    let webauthn = webauthn(db, client).await?;
    let said = webauthn.identify_discoverable_authentication(&shown);
    let (person, credential) = said.map_err(|_| refused())?;
    if only.is_some_and(|only| only != person) {
        return Err(refused());
    }
    let mut tx = db.begin().await?;
    let found = passkeys::find(&mut *tx, credential).await?;
    let found = found.filter(|found| found.person == person).ok_or_else(refused)?;
    let mut passkey: Passkey = serde_json::from_value(found.data)?;
    let result = webauthn.finish_discoverable_authentication_v2(&shown, state, &passkey);
    passkey.update_credential(&result.map_err(|_| refused())?);
    passkeys::used(&mut *tx, found.id, serde_json::to_value(passkey)?).await?;
    tx.commit().await?;
    Ok((jar, person, found.id))
}
