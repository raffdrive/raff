//! An authenticator app after the password, for whoever wants that.

use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::{code, key, vault::Vault};
use raff_db::{Db, PgConnection, actions, codes, people};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::device::{Client, LoggedIn, Proof, log_in};
use crate::limits::Limits;
use crate::step::{self, Step};

fn place(person: Uuid) -> String {
    format!("codes {person}")
}

fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

#[derive(Serialize, ToSchema)]
struct NewSecret {
    secret: String,
    /// The same as a link, for a QR code.
    url: String,
}

/// A secret for the app on the phone. Nothing is saved until a first code proves that it works.
#[post("/api/me/codes/new")]
async fn new_codes(me: LoggedIn) -> ApiResult<Json<NewSecret>> {
    let new = code::new(&me.session.email);
    let new = new.ok_or_else(|| ApiError::internal("cannot make a secret for codes"))?;
    Ok(Json(NewSecret { secret: new.secret, url: new.url }))
}

#[derive(Deserialize, ToSchema)]
struct TurnOn {
    secret: String,
    /// The first one from the app.
    code: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Recovery {
    /// Shown only this one time.
    recovery_codes: Vec<String>,
}

/// From now on my password alone is not enough.
#[put("/api/me/codes")]
async fn turn_codes_on(
    State(db): State<Db>,
    State(vault): State<Vault>,
    me: LoggedIn,
    Json(TurnOn { secret, code }): Json<TurnOn>,
) -> ApiResult<Json<Recovery>> {
    me.must_be_confirmed()?;
    let step = code::check(&secret, &key::typed(&code), now());
    let step = step.ok_or_else(|| {
        ApiError::bad_request("This code is wrong. Use the newest one from your app.")
    })?;
    let person = me.session.person;
    let locked = vault.lock(&place(person), &secret);
    let locked = locked.ok_or_else(|| ApiError::internal("cannot lock the secret for codes"))?;
    let recovery_codes = (0..10).map(|_| key::to_type(4)).collect::<Result<Vec<_>, _>>()?;
    let hashes = recovery_codes.iter().map(|code| key::fingerprint(&key::typed(code)).to_vec());

    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    codes::turn_on(&mut tx, person, &locked, step, &hashes.collect::<Vec<_>>()).await?;
    actions::add(&mut *tx, me.who(), actions::What::CodeOn, json!({})).await?;
    tx.commit().await?;
    Ok(Json(Recovery { recovery_codes }))
}

/// From now on my password is enough.
#[delete("/api/me/codes")]
async fn turn_codes_off(State(db): State<Db>, me: LoggedIn) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    codes::turn_off(&mut tx, me.session.person).await?;
    actions::add(&mut *tx, me.who(), actions::What::CodeOff, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
struct Typed {
    /// From the app, or a recovery code.
    code: String,
}

/// The second half of a login, after the password.
#[post("/api/login/code")]
async fn login_with_code(
    State(db): State<Db>,
    State(vault): State<Vault>,
    State(limits): State<Limits>,
    client: Client,
    jar: CookieJar,
    Json(typed): Json<Typed>,
) -> ApiResult<CookieJar> {
    // Only a right code uses the step up, so they may try again until its time is over.
    let Some(Step::Code { person, password }) = step::find(&db, &jar, &client).await? else {
        return Err(step::too_late());
    };
    limits.one_more_code(person)?;
    // All in one, so nobody loses a recovery code without getting in.
    let mut tx = db.begin().await?;
    people::lock(&mut *tx, person).await?;
    if !is_right(&mut tx, &vault, person, &typed.code).await? {
        // Worth a line of its own: whoever this is, they know the password.
        let who = actions::Who { person: Some(person), session: None, ip: Some(client.ip) };
        actions::add(&mut *tx, who, actions::What::LoginFailed, json!({ "code": true })).await?;
        tx.commit().await?;
        return Err(ApiError::forbidden("This code is wrong, or it was used before."));
    }
    let (jar, Some(_)) = step::take(&mut *tx, jar, &client).await? else {
        return Err(step::too_late());
    };
    log_in(tx, jar, &client, person, Proof::Password { hash: password, with_code: true }).await
}

async fn is_right(
    db: &mut PgConnection,
    vault: &Vault,
    person: Uuid,
    typed: &str,
) -> ApiResult<bool> {
    let typed = key::typed(typed);
    let locked = codes::secret(&mut *db, person).await?;
    let is_on = locked.is_some();
    let secret = locked.and_then(|locked| vault.unlock(&place(person), &locked));
    if is_on && secret.is_none() {
        tracing::error!(%person, "cannot open the secret for codes, is the key in the data folder the old one?");
    }
    if let Some(step) = secret.and_then(|secret| code::check(&secret, &typed, now())) {
        return Ok(codes::use_step(db, person, step).await?);
    }
    Ok(codes::use_recovery(db, person, &key::fingerprint(&typed)).await?)
}
