//! What only admins can do.

use axkit::prelude::*;
use raff_db::{Db, PgConnection, actions, people, sso};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::Admin;
use crate::env::{self, tidy};
use crate::login::checked_name;
use crate::oidc::Oidc;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct SsoSettings {
    all: Vec<sso::SsoDetails>,
    /// This one comes from environment variables. Only there can it be changed.
    fixed: Option<Uuid>,
    /// Nobody gets in without an SSO: no password, code or passkey counts.
    only: bool,
    /// An environment variable says so. Only there can it be changed.
    only_is_fixed: bool,
}

#[get("/api/admin/sso")]
async fn sso_settings(
    State(db): State<Db>,
    State(env): State<env::Sso>,
    _: Admin,
) -> ApiResult<Json<SsoSettings>> {
    let all = sso::list(&db).await?;
    Ok(Json(SsoSettings {
        fixed: all.iter().find(|sso| env.is(&sso.issuer)).map(|sso| sso.id),
        all,
        only: sso::is_only(&db).await?,
        only_is_fixed: env.only.is_some(),
    }))
}

pub fn fixed() -> ApiError {
    ApiError::conflict("This is set by an environment variable. Change it there.")
}

/// Before an admin takes a way in away from everybody: one of them must still be able to log in.
async fn keep_an_admin(tx: &mut PgConnection) -> ApiResult<()> {
    let nobody = "Then no admin could log in any more. Connect your own account with an SSO first, \
                  in the settings.";
    let admins = people::lock_admins(&mut *tx).await?;
    people::can_log_in(tx, &admins).await?.then_some(()).ok_or_else(|| ApiError::conflict(nobody))
}

#[derive(Deserialize, ToSchema)]
struct Only {
    only: bool,
}

/// From now on nobody gets in without an SSO, or everybody can again. Whoever is logged in stays.
#[put("/api/admin/sso/only")]
async fn only_sso(
    State(db): State<Db>,
    State(env): State<env::Sso>,
    Admin(me): Admin,
    Json(Only { only }): Json<Only>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    env.only.is_none().then_some(()).ok_or_else(fixed)?;
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    sso::set_only(&mut *tx, only).await?;
    if only {
        keep_an_admin(&mut tx).await?;
    }
    let what = if only { actions::What::OnlySsoOn } else { actions::What::OnlySsoOff };
    actions::add(&mut *tx, me.who(), what, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct SaveSso {
    name: String,
    issuer: String,
    client_id: String,
    /// Only needed for a new SSO, or to change it.
    client_secret: Option<String>,
    /// The SSO gave us none, because PKCE is enough for it.
    #[serde(default)]
    without_secret: bool,
    new_people: bool,
    is_on: bool,
}

/// Adds an SSO, or changes the one with this address. Another address is another SSO: its people
/// are not the same people, even if they have the same IDs there.
#[put("/api/admin/sso")]
async fn save_sso(
    State(db): State<Db>,
    State(oidc): State<Oidc>,
    State(env): State<env::Sso>,
    Admin(me): Admin,
    Json(new): Json<SaveSso>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    if env.is(&new.issuer) {
        return Err(fixed());
    }
    let old = sso::list(&db).await?;
    let is_known = |issuer: &str| old.iter().any(|sso| sso.issuer == issuer);
    let known = is_known(&new.issuer);
    let issuer = if known { new.issuer } else { find(&oidc, &new.issuer).await? };
    let secret = new.client_secret.as_deref().map(str::trim).filter(|secret| !secret.is_empty());
    let secret = secret.map(|secret| {
        let locked = oidc.lock(&issuer, secret);
        locked.ok_or_else(|| ApiError::internal("cannot lock the secret of an SSO"))
    });
    let secret = if new.without_secret { Some(vec![]) } else { secret.transpose()? };
    let client_id = new.client_id.trim();
    if client_id.is_empty() || client_id.contains(char::is_control) {
        return Err(ApiError::bad_request("Please type the client ID."));
    }
    let save = sso::Save {
        issuer: &issuer,
        name: checked_name(&new.name)?,
        client_id,
        client_secret: secret.as_deref(),
        new_people: new.new_people,
        is_on: new.is_on,
    };
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    if !sso::save(&mut *tx, save).await? {
        return Err(ApiError::bad_request("Please type the client secret."));
    }
    if !new.is_on {
        keep_an_admin(&mut tx).await?;
    }
    let what = if is_known(&issuer) { actions::What::SsoChanged } else { actions::What::SsoAdded };
    let detail = json!({ "sso": new.name, "isOn": new.is_on, "newPeople": new.new_people });
    actions::add(&mut *tx, me.who(), what, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The exact address of an SSO.
pub async fn find(oidc: &Oidc, typed: &str) -> ApiResult<String> {
    let typed = tidy(typed);
    let Err(trouble) = oidc.about(typed).await else { return Ok(typed.into()) };
    let with_slash = format!("{typed}/");
    if oidc.about(&with_slash).await.is_ok() {
        return Ok(with_slash);
    }
    tracing::info!(address = typed, trouble = trouble.why, "there is no SSO here");
    let why = trouble.why.rsplit(": ").next().unwrap_or_default();
    Err(ApiError::bad_request(format!("There is no SSO at this address. ({why})")))
}

/// Removes an SSO. Whoever only used this one needs a new invitation.
#[delete("/api/admin/sso/{id}")]
async fn remove_sso(
    State(db): State<Db>,
    State(env): State<env::Sso>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    let sso = sso::remove(&mut *tx, id).await?;
    let sso = sso.ok_or_else(|| ApiError::not_found("This SSO does not exist."))?;
    if env.is(&sso.issuer) {
        return Err(fixed());
    }
    keep_an_admin(&mut tx).await?;
    let detail = json!({ "sso": sso.name });
    actions::add(&mut *tx, me.who(), actions::What::SsoRemoved, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
