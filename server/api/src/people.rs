//! Admins look after people, and invite them with a link. It comes by mail if there is a mail server.
//! In any case the admin sees it too, and can pass it on.

use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::key;
use raff_db::people::{Change, Changed, Person};
use raff_db::{Db, PgConnection, actions, invitations, people, sessions};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::{Admin, Client, Proof, log_in};
use crate::languages::{self, Language};
use crate::letters::{self, Letter};
use crate::limits::Limits;
use crate::login::{address, checked_email, checked_name, new_password};
use crate::mail::{Post, Problem};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Search {
    /// Any part of a name or an email.
    #[serde(default)]
    text: String,
}

/// The newest 100 people, or those that fit the search.
#[get("/api/admin/people")]
async fn list_people(
    State(db): State<Db>,
    _: Admin,
    Query(search): Query<Search>,
) -> ApiResult<Json<Vec<Person>>> {
    if search.text.contains('\0') {
        return Ok(Json(vec![]));
    }
    Ok(Json(people::search(&db, search.text.trim()).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct NewPerson {
    name: String,
    email: String,
    is_admin: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Link {
    /// Works for a week, and only once.
    link: String,
    /// They got it by mail too.
    is_mailed: bool,
    /// Why the mail was not sent. Nothing if there is no mail server.
    #[serde(serialize_with = "languages::said")]
    trouble: Option<String>,
}

/// Sends the link too, if there is a mail server. If that fails, there is still the link.
async fn send(
    db: &Db,
    post: &Post,
    (person, link): (Uuid, String),
    letter: Letter,
) -> ApiResult<Link> {
    let Some(server) = post.open(db).await? else {
        return Ok(Link { link, is_mailed: false, trouble: None });
    };
    let (name, email) = people::who(db, person).await?;
    let sent = match server {
        Ok(server) => post.send(&server, (&name, &email), &letter).await,
        Err(problem) => Err(problem),
    };
    let trouble = sent.err().map(Problem::why);
    Ok(Link { link, is_mailed: trouble.is_none(), trouble })
}

/// Adds somebody and makes a link for them.
#[post("/api/admin/people", timeout = none)]
async fn invite(
    State(db): State<Db>,
    State(post): State<Post>,
    Admin(me): Admin,
    Json(new): Json<NewPerson>,
) -> ApiResult<Json<Link>> {
    me.must_be_confirmed()?;
    let (name, email) = (checked_name(&new.name)?, checked_email(&new.email)?);
    let mut tx = db.begin().await?;
    let person = people::add(&mut *tx, name, email, new.is_admin).await?.ok_or_else(taken)?;
    let detail = json!({ "person": person, "name": name, "isAdmin": new.is_admin });
    actions::add(&mut *tx, me.who(), actions::What::PersonAdded, detail).await?;
    let link = make_link(&mut tx, person).await?;
    tx.commit().await?;
    let letter = letters::invitation(me.client.language, &me.session.name, &link);
    Ok(Json(send(&db, &post, (person, link), letter).await?))
}

/// A new link for somebody who lost the first one, or their password.
#[post("/api/admin/people/{id}/link", timeout = none)]
async fn invite_again(
    State(db): State<Db>,
    State(post): State<Post>,
    Admin(me): Admin,
    Path(person): Path<Uuid>,
) -> ApiResult<Json<Link>> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    if !people::lock(&mut *tx, person).await? {
        return Err(ApiError::not_found("This person does not exist, or is disabled."));
    }
    let detail = json!({ "person": person });
    actions::add(&mut *tx, me.who(), actions::What::PersonInvited, detail).await?;
    let was_here = actions::has_logged_in(&mut *tx, person).await?;
    let theirs = Language::named(&people::language(&mut *tx, person).await?);
    let link = make_link(&mut tx, person).await?;
    tx.commit().await?;
    let letter = if was_here {
        letters::new_link(theirs.unwrap_or(Language::ENGLISH), &me.session.name, &link)
    } else {
        // Nobody knows yet what they read. Most likely the same as whoever invites them.
        letters::invitation(me.client.language, &me.session.name, &link)
    };
    Ok(Json(send(&db, &post, (person, link), letter).await?))
}

/// The key comes after a `#`, so the browser never sends it and no proxy writes it down.
async fn make_link(tx: &mut PgConnection, person: Uuid) -> ApiResult<String> {
    let key = key::new()?;
    invitations::make(&mut *tx, person, &key::fingerprint(&key)).await?;
    Ok(format!("{}/invited#{key}", address(tx).await?))
}

/// `raff link <email>` on the server itself, without a login.
pub async fn link_for(db: &Db, email: &str) -> ApiResult<String> {
    let nobody = || ApiError::not_found("Nobody can log in with this email.");
    let person = people::login(db, email).await?.ok_or_else(nobody)?.person;
    let mut tx = db.begin().await?;
    people::lock(&mut *tx, person).await?.then_some(()).ok_or_else(nobody)?;
    let who = actions::Who { person: None, session: None, ip: None };
    let detail = json!({ "person": person, "on": "the server" });
    actions::add(&mut *tx, who, actions::What::PersonInvited, detail).await?;
    let link = make_link(&mut tx, person).await?;
    tx.commit().await?;
    Ok(link)
}

fn taken() -> ApiError {
    ApiError::conflict("There is already an account with this email.")
}

/// Changes somebody, makes them an admin, or switches them off or on.
#[put("/api/admin/people/{id}")]
async fn change_person(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(person): Path<Uuid>,
    Json(mut new): Json<Change>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    if let Some(name) = &mut new.name {
        *name = checked_name(name)?.into();
    }
    if let Some(email) = &mut new.email {
        *email = checked_email(email)?.into();
    }
    let is_off = new.is_off == Some(true);
    if person == me.session.person && (is_off || new.is_admin == Some(false)) {
        return Err(ApiError::conflict("Another admin has to do this for you."));
    }
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    match people::change(&mut *tx, person, &new).await? {
        Changed::Yes => {}
        Changed::NoSuchPerson => return Err(ApiError::not_found("This person does not exist.")),
        Changed::EmailTaken => return Err(taken()),
    }
    if is_off {
        invitations::remove(&mut *tx, person).await?;
        sessions::end_all(&mut *tx, person).await?;
    }
    let detail = json!({ "person": person, "now": new });
    actions::add(&mut *tx, me.who(), actions::What::PersonChanged, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
struct Key {
    /// What comes after the `#` in the link.
    key: String,
}

#[derive(Serialize, ToSchema)]
struct Invited {
    name: String,
    email: String,
}

fn no_link() -> ApiError {
    ApiError::not_found("This link was already used, or it is too old. Ask for a new one.")
}

/// Who is this link for?
#[post("/api/invited/who")]
async fn invited(
    State(db): State<Db>,
    State(limits): State<Limits>,
    client: Client,
    Json(Key { key }): Json<Key>,
) -> ApiResult<Json<Invited>> {
    limits.one_more_visit(client.ip)?;
    let invited = invitations::find(&db, &key::fingerprint(&key)).await?.ok_or_else(no_link)?;
    Ok(Json(Invited { name: invited.name, email: invited.email }))
}

#[derive(Deserialize, ToSchema)]
struct Accept {
    /// What comes after the `#` in the link.
    key: String,
    password: String,
}

/// Uses a link up, for a password or for an SSO. Whoever has a link may have lost everything else,
/// maybe to a thief. So nothing from before lets anybody in: no password, code, passkey, SSO or
/// device. The caller adds the new way in. False if it is too late.
pub async fn use_link(
    tx: &mut PgConnection,
    key: &[u8],
    person: Uuid,
    client: &Client,
    with: &str,
) -> ApiResult<bool> {
    if !people::lock(&mut *tx, person).await? || !invitations::use_up(&mut *tx, key).await? {
        return Ok(false);
    }
    people::forget_ways_in(&mut *tx, person).await?;
    sessions::end_all(&mut *tx, person).await?;
    let who = actions::Who { person: Some(person), session: None, ip: Some(client.ip) };
    let detail = json!({ "with": with });
    actions::add(&mut *tx, who, actions::What::InvitationUsed, detail).await?;
    Ok(true)
}

/// Uses a link: chooses a password and logs in.
#[post("/api/invited")]
async fn accept(
    State(db): State<Db>,
    State(limits): State<Limits>,
    client: Client,
    jar: CookieJar,
    Json(Accept { key, password }): Json<Accept>,
) -> ApiResult<CookieJar> {
    limits.one_more_visit(client.ip)?;
    let key = key::fingerprint(&key);
    let person = invitations::find(&db, &key).await?.ok_or_else(no_link)?.person;
    let new = new_password(password).await?;
    let mut tx = db.begin().await?;
    if !use_link(&mut tx, &key, person, &client, "password").await? {
        return Err(no_link());
    }
    people::change_password(&mut *tx, person, None, &new).await?;
    let proof = Proof::Password { hash: key::fingerprint(&new), with_code: false };
    log_in(tx, jar, &client, person, proof).await
}
