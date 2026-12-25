//! What only admins can do.

use axkit::prelude::*;
use raff_db::{Db, actions, sso};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::device::Admin;
use crate::login::checked_name;
use crate::oidc::Oidc;

#[get("/api/admin/sso")]
async fn list_sso(State(db): State<Db>, _: Admin) -> ApiResult<Json<Vec<sso::SsoDetails>>> {
    Ok(Json(sso::list(&db).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct SaveSso {
    name: String,
    issuer: String,
    client_id: String,
    /// Only needed for a new SSO, or to change it.
    client_secret: Option<String>,
    new_people: bool,
    is_on: bool,
}

/// Adds an SSO, or changes the one with this address. Another address is another SSO: its people
/// are not the same people, even if they have the same IDs there.
#[put("/api/admin/sso")]
async fn save_sso(
    State(db): State<Db>,
    State(oidc): State<Oidc>,
    Admin(me): Admin,
    Json(new): Json<SaveSso>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let old = sso::list(&db).await?;
    let is_known = |issuer: &str| old.iter().any(|sso| sso.issuer == issuer);
    let known = is_known(&new.issuer);
    let issuer = if known { new.issuer } else { find(&oidc, &new.issuer).await? };
    let secret = new.client_secret.as_deref().map(str::trim).filter(|secret| !secret.is_empty());
    let secret = secret.map(|secret| {
        let locked = oidc.lock(&issuer, secret);
        locked.ok_or_else(|| ApiError::internal("cannot lock the secret of an SSO"))
    });
    let secret = secret.transpose()?;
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
    let what = if is_known(&issuer) { actions::What::SsoChanged } else { actions::What::SsoAdded };
    let detail = json!({ "sso": new.name, "isOn": new.is_on, "newPeople": new.new_people });
    actions::add(&mut *tx, me.who(), what, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The exact address of an SSO. People often paste the longer address of its description, or they
/// have one slash too many or too few at the end.
async fn find(oidc: &Oidc, typed: &str) -> ApiResult<String> {
    let typed = typed.trim().trim_end_matches('/');
    let typed = typed.trim_end_matches("/.well-known/openid-configuration").trim_end_matches('/');
    let Err(trouble) = oidc.about(typed).await else { return Ok(typed.into()) };
    let with_slash = format!("{typed}/");
    if oidc.about(&with_slash).await.is_ok() {
        return Ok(with_slash);
    }
    Err(ApiError::bad_request(format!("There is no SSO at this address. {}", trouble.0)))
}

/// Removes an SSO. Whoever only used this one needs a new invitation.
#[delete("/api/admin/sso/{id}")]
async fn remove_sso(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    let name = sso::remove(&mut *tx, id).await?;
    let name = name.ok_or_else(|| ApiError::not_found("This SSO does not exist."))?;
    let detail = json!({ "sso": name });
    actions::add(&mut *tx, me.who(), actions::What::SsoRemoved, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
