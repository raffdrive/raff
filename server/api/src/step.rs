//! A login that is only half done, for example while somebody is at the SSO. The database remembers
//! what we need, and a cookie ties it to this browser. It lasts ten minutes and works once.

use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::key;
use raff_db::{Db, PgExecutor, login_steps};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::{Client, step_cookie};
use crate::{apps, passkeys, sso};

#[derive(Serialize, Deserialize)]
pub enum Step {
    /// They are at the SSO.
    Sso(sso::Away),
    /// The password with this fingerprint was right, the authenticator code is still missing.
    Code { person: Uuid, password: [u8; 32] },
    /// The browser is asking for a passkey.
    Passkey(passkeys::Asked),
    /// The browser is making a new passkey for somebody who is logged in.
    NewPasskey(passkeys::Making),
    /// The browser let the app on this phone in, and the app is about to come.
    App(apps::Allowed),
    /// The same, when the app only needs to know that it is still them.
    Proof(apps::Proof),
}

/// `key` finds it again, and nobody else may know it.
pub async fn start(
    db: &Db,
    jar: CookieJar,
    client: &Client,
    key: String,
    step: Step,
) -> ApiResult<CookieJar> {
    login_steps::start(db, &key::fingerprint(&key), step).await?;
    Ok(jar.add(step_cookie(client, key)))
}

/// The step of this browser, to look at. It stays.
pub async fn find(db: &Db, jar: &CookieJar, client: &Client) -> ApiResult<Option<Step>> {
    let cookie = step_cookie(client, String::new());
    let Some(key) = jar.get(cookie.name()) else { return Ok(None) };
    Ok(login_steps::find(db, &key::fingerprint(key.value())).await?)
}

/// The step of this browser and its key.
pub async fn take(
    db: impl PgExecutor<'_>,
    jar: CookieJar,
    client: &Client,
) -> ApiResult<(CookieJar, Option<(String, Step)>)> {
    let cookie = step_cookie(client, String::new());
    let Some(key) = jar.get(cookie.name()).map(|cookie| cookie.value().to_owned()) else {
        return Ok((jar, None));
    };
    let step = login_steps::take(db, &key::fingerprint(&key)).await?;
    Ok((jar.remove(cookie), step.map(|step| (key, step))))
}

/// Whoever took too long, or comes back with another browser.
pub fn too_late() -> ApiError {
    ApiError::conflict("This took too long. Please start again.")
}
