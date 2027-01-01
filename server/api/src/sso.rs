//! Logging in through an SSO: the browser leaves for the SSO and comes back with a code.

use axkit::axum::response::Redirect;
use axkit::prelude::*;
use axum_extra::extract::cookie::CookieJar;
use raff_core::key;
use raff_db::sso::Provider;
use raff_db::{Db, actions, invitations, people, sessions, sso};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::{Client, LoggedIn, Proof, log_in};
use crate::limits::Limits;
use crate::login::{SetupCode, address, checked_email, checked_name, first_person, origin};
use crate::oidc::{Oidc, Trip, Trouble, Visitor};
use crate::people::use_link;
use crate::step::{self, Step};

/// This page only says that they proved who they are, and closes itself.
const PROVED: &str = "/proved";

/// Why somebody goes to the SSO.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    LogIn,
    /// Raff is new, and they will be its first person.
    SetUp,
    /// They are logged in and want to use this SSO from now on.
    Connect,
    /// They are logged in and prove again who they are, before they change something important.
    Confirm,
}

/// What we remember while somebody is at the SSO.
#[derive(Serialize, Deserialize)]
pub struct Away {
    provider: Uuid,
    why: Why,
    /// Where they have Raff open, and where the SSO sends them back to.
    address: String,
    /// The device that is already logged in, unless they want to log in.
    session: Option<Uuid>,
    /// The page they want to see afterwards.
    to: String,
    /// The fingerprint of the link that invited them.
    invitation: Option<[u8; 32]>,
    trip: Trip,
}

/// What the website explains to somebody who came back without success.
#[derive(Debug)]
enum Problem {
    /// They took too long, or came back in another browser.
    TooLate,
    /// The SSO said no.
    Refused,
    /// The SSO does not answer.
    Silent,
    /// They logged in there, but something is not set up correctly. The log says what.
    Broken,
    /// The SSO knows them, but Raff does not.
    NotInvited,
    /// The SSO did not tell their email, or it says that nobody checked it.
    NoEmail,
    /// Somebody here has this email already. It could be somebody else.
    EmailTaken,
    /// This account of the SSO belongs to somebody else here.
    OtherPerson,
}

#[derive(Deserialize, ToSchema)]
struct Leave {
    why: Why,
    /// The page they want to see afterwards.
    to: String,
    /// The key of the link that invited them.
    invitation: Option<String>,
    /// For a new Raff: the code from the log of the server.
    code: Option<String>,
    /// They want another account, so the SSO has to ask, even if it still knows somebody.
    #[serde(default)]
    another: bool,
}

#[derive(Serialize, ToSchema)]
struct Left {
    url: String,
}

/// Where the browser has to go now.
#[post("/api/sso/{id}/start", ok = Left)]
#[expect(clippy::too_many_arguments, reason = "each one is a part of the request")]
async fn leave(
    State(db): State<Db>,
    State(oidc): State<Oidc>,
    State(limits): State<Limits>,
    State(from_log): State<SetupCode>,
    client: Client,
    me: Result<LoggedIn, ApiError>,
    jar: CookieJar,
    Path(id): Path<Uuid>,
    Json(Leave { why, to, invitation, code, another }): Json<Leave>,
) -> ApiResult<(CookieJar, Json<Left>)> {
    limits.one_more_visit(client.ip)?;
    let session = match why {
        Why::LogIn => None,
        Why::SetUp => {
            from_log.check(&limits, &client, &code.unwrap_or_default())?;
            None
        }
        Why::Confirm => Some(me?.session.id),
        Why::Connect => {
            let me = me?;
            me.must_be_confirmed()?;
            Some(me.session.id)
        }
    };
    let provider = sso::find(&db, id).await?;
    let provider = provider.ok_or_else(|| ApiError::not_found("This SSO does not exist."))?;
    let address = match why {
        Why::SetUp => origin(&client)?.into(),
        _ => address(&db).await?,
    };
    if client.origin.as_ref() != Some(&address) {
        // The SSO sends people back to only one address, so they have to start there.
        return Ok((jar, Json(Left { url: address + "/login" })));
    }
    // Only pages of our own website, or a link could send people anywhere after their login.
    let is_ours = to.starts_with('/')
        && !to.starts_with("//")
        && !to.contains('\\')
        && to.len() < 2000
        && to.bytes().all(|letter| letter.is_ascii_graphic());
    let to = if is_ours { to } else { "/".into() };

    let state = key::new()?;
    let again = another || why == Why::Confirm;
    let left = oidc.leave(&provider, &address, state.clone(), again).await;
    let (url, trip) = left.map_err(|trouble| {
        note(&provider, &trouble);
        let name = &provider.name;
        ApiError::new(
            StatusCode::BAD_GATEWAY,
            if trouble.is_silent {
                format!("{name} does not answer.")
            } else {
                format!("{name} is not set up correctly. The exact reason is in the server log.")
            },
        )
    })?;
    let invitation = invitation.map(|key| key::fingerprint(&key));
    let away = Step::Sso(Away { provider: id, why, address, session, to, invitation, trip });
    Ok((step::start(&db, jar, &client, state, away).await?, Json(Left { url })))
}

fn note(provider: &Provider, trouble: &Trouble) {
    tracing::warn!(sso = provider.name, trouble = trouble.why, "the login with the SSO failed");
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Back {
    #[serde(default)]
    state: String,
    /// Without it, the SSO said no.
    code: Option<String>,
    /// Why it said no.
    error: Option<String>,
    error_description: Option<String>,
    /// Who sends them. Not every SSO says it.
    iss: Option<String>,
}

/// Here the SSO sends people back to.
#[get("/api/sso/callback", responses((status = 303), (status = "4XX"), (status = "5XX")))]
async fn come_back(
    State(db): State<Db>,
    State(oidc): State<Oidc>,
    client: Client,
    me: Result<LoggedIn, ApiError>,
    jar: CookieJar,
    Query(back): Query<Back>,
) -> ApiResult<(CookieJar, Redirect)> {
    let me = me.ok();
    let device = me.as_ref().map(|me| me.session.id);
    // Only the browser that left may come back. Otherwise somebody could send others a link that
    // logs them in to a wrong account.
    let (jar, away) = match step::take(&db, jar, &client).await? {
        (jar, Some((state, Step::Sso(away))))
            if state == back.state && (away.session.is_none() || away.session == device) =>
        {
            (jar, away)
        }
        (jar, _) => return Ok((jar, Redirect::to("/login?problem=TooLate"))),
    };
    let (why, to, provider) = (away.why, away.to.clone(), away.provider);
    match arrive(&db, &oidc, &client, me.as_ref(), away, back).await? {
        Ok((person, proof)) if matches!(why, Why::LogIn | Why::SetUp) => {
            Ok((log_in(db.begin().await?, jar, &client, person, proof).await?, Redirect::to(&to)))
        }
        Ok(_) => Ok((jar, Redirect::to(&to))),
        Err(problem) => {
            let page = match why {
                Why::LogIn => "/login",
                Why::SetUp => "/setup",
                // This one is in a window of its own, beside the page that waits for it.
                Why::Confirm if to == PROVED => PROVED,
                Why::Connect | Why::Confirm => "/settings",
            };
            Ok((jar, Redirect::to(&format!("{page}?problem={problem:?}&sso={provider}"))))
        }
    }
}

/// Who is it, and may they do what they came for?
async fn arrive(
    db: &Db,
    oidc: &Oidc,
    client: &Client,
    me: Option<&LoggedIn>,
    away: Away,
    back: Back,
) -> ApiResult<Result<(Uuid, Proof), Problem>> {
    let Some(sso) = sso::find(db, away.provider).await? else { return Ok(Err(Problem::Refused)) };
    if let Some(error) = back.error {
        let trouble = [Some(error), back.error_description].into_iter().flatten();
        note(&sso, &Trouble::new(&trouble.collect::<Vec<_>>().join(": ")));
    }
    let from_another = back.iss.is_some_and(|iss| iss != sso.issuer);
    let Some(code) = back.code.filter(|_| !from_another) else { return Ok(Err(Problem::Refused)) };
    let visitor = match oidc.come_back(&sso, &away.address, away.trip, code).await {
        Ok(visitor) => visitor,
        Err(trouble) => {
            note(&sso, &trouble);
            return Ok(Err(if trouble.is_silent { Problem::Silent } else { Problem::Broken }));
        }
    };
    // That took a moment. Is this SSO still on, and may it still bring new people?
    let Some(sso) = sso::find(db, sso.id).await? else { return Ok(Err(Problem::Refused)) };
    let known = sso::known(db, sso.id, &visitor.subject).await?;
    if known.as_ref().is_some_and(|known| known.is_disabled) {
        return Ok(Err(Problem::Refused));
    }
    let (subject, is_fresh) = (visitor.subject.clone(), visitor.just_proved_it);
    let person = match (away.why, known.map(|known| known.person), me) {
        (Why::LogIn, known, _) if let Some(link) = &away.invitation => {
            accept(db, client, &sso, visitor, link, known).await?
        }
        (Why::LogIn, Some(person), _) => Ok(person),
        (Why::LogIn, None, _) if sso.new_people => new_person(db, client, &sso, visitor).await?,
        (Why::LogIn, None, _) => Err(Problem::NotInvited),
        (Why::SetUp, ..) => set_up(db, client, &sso, visitor, &away.address).await?,
        (_, _, None) => Err(Problem::TooLate),
        (_, Some(person), Some(me)) if person != me.session.person => Err(Problem::OtherPerson),
        (Why::Connect, Some(person), _) => Ok(person), // it was connected before
        (Why::Connect, None, Some(me)) => connect(db, me, &sso, visitor).await?,
        (Why::Confirm, Some(person), Some(me)) if is_fresh => {
            sessions::confirm(db, me.session.id).await?;
            Ok(person)
        }
        (Why::Confirm, ..) => Err(Problem::Refused),
    };
    Ok(person.map(|person| (person, Proof::Sso { provider: sso.id, subject, is_fresh })))
}

/// Somebody we do not know yet. The email never decides who they are, or whoever changes their
/// email at the SSO would get into the account of somebody else.
async fn new_person(
    db: &Db,
    client: &Client,
    sso: &Provider,
    visitor: Visitor,
) -> ApiResult<Result<Uuid, Problem>> {
    let email = visitor.email.unwrap_or_default();
    let Ok(email) = checked_email(&email) else { return Ok(Err(Problem::NoEmail)) };
    let name = visitor.name.unwrap_or_default();
    let name = checked_name(&name).unwrap_or(email);
    let mut tx = db.begin().await?;
    if people::is_email_off(&mut *tx, email).await? {
        // Or whoever an admin switched off would come back as somebody new.
        return Ok(Err(Problem::Refused));
    }
    let Some(person) = people::add(&mut *tx, name, email, false).await? else {
        return Ok(Err(Problem::EmailTaken));
    };
    if !sso::connect(&mut *tx, sso.id, &visitor.subject, person).await? {
        return Ok(Err(Problem::TooLate)); // the same person, twice at the same moment
    }
    let who = actions::Who { person: Some(person), session: None, ip: Some(client.ip) };
    let detail = json!({ "sso": sso.name });
    actions::add(&mut *tx, who, actions::What::PersonAdded, detail).await?;
    tx.commit().await?;
    Ok(Ok(person))
}

/// Whoever has the code from the log. They become the first person of a new Raff.
async fn set_up(
    db: &Db,
    client: &Client,
    sso: &Provider,
    visitor: Visitor,
    address: &str,
) -> ApiResult<Result<Uuid, Problem>> {
    let email = visitor.email.unwrap_or_default();
    let Ok(email) = checked_email(&email) else { return Ok(Err(Problem::NoEmail)) };
    let name = visitor.name.unwrap_or_default();
    let name = checked_name(&name).unwrap_or(email);
    let mut tx = db.begin().await?;
    let Some(person) = first_person(&mut tx, client, address, name, email).await? else {
        return Ok(Err(Problem::TooLate));
    };
    sso::connect(&mut *tx, sso.id, &visitor.subject, person).await?;
    tx.commit().await?;
    Ok(Ok(person))
}

/// Somebody with a link. From now on they are the person it was made for.
async fn accept(
    db: &Db,
    client: &Client,
    sso: &Provider,
    visitor: Visitor,
    link: &[u8; 32],
    known: Option<Uuid>,
) -> ApiResult<Result<Uuid, Problem>> {
    let invited = invitations::find(db, link).await?.map(|invited| invited.person);
    let Some(person) = invited else { return Ok(Err(Problem::TooLate)) };
    if known.is_some_and(|known| known != person) {
        return Ok(Err(Problem::OtherPerson));
    }
    let mut tx = db.begin().await?;
    if !use_link(&mut tx, link, person, client, &sso.name).await? {
        return Ok(Err(Problem::TooLate));
    }
    if !sso::connect(&mut *tx, sso.id, &visitor.subject, person).await? {
        return Ok(Err(Problem::OtherPerson));
    }
    tx.commit().await?;
    Ok(Ok(person))
}

async fn connect(
    db: &Db,
    me: &LoggedIn,
    sso: &Provider,
    visitor: Visitor,
) -> ApiResult<Result<Uuid, Problem>> {
    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    if !sso::connect(&mut *tx, sso.id, &visitor.subject, me.session.person).await? {
        return Ok(Err(Problem::OtherPerson));
    }
    let detail = json!({ "sso": sso.name });
    actions::add(&mut *tx, me.who(), actions::What::SsoConnected, detail).await?;
    tx.commit().await?;
    Ok(Ok(me.session.person))
}

/// I no longer want to log in with this SSO.
#[delete("/api/me/sso/{id}")]
async fn disconnect(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let person = me.session.person;
    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    if let Some(name) = sso::disconnect(&mut *tx, id, person).await? {
        if !people::can_log_in(&mut *tx, &[person]).await? {
            return Err(ApiError::conflict(if sso::is_only(&mut *tx).await? {
                "This is your only login method."
            } else {
                "This is your only login method. Set a password first."
            }));
        }
        let detail = json!({ "sso": name });
        actions::add(&mut *tx, me.who(), actions::What::SsoDisconnected, detail).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
