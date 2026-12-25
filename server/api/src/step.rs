//! A login that is only half done, for example while somebody is at the SSO. The database remembers
//! what we need, and a cookie ties it to this browser. It lasts ten minutes and works once.

use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::key;
use raff_db::{Db, login_steps};
use serde::{Deserialize, Serialize};

use crate::device::{Client, step_cookie};
use crate::sso;

#[derive(Serialize, Deserialize)]
pub enum Step {
    /// They are at the SSO.
    Sso(sso::Away),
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

/// The step of this browser and its key.
pub async fn take(
    db: &Db,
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
