//! Mails. Every Raff sends them with a mail server of its own, which an admin or an environment
//! variable names. Without one everything else still works.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axkit::prelude::*;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use raff_core::vault::Vault;
use raff_db::{Db, actions, settings};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::admin::fixed;
use crate::device::Admin;
use crate::letters::{self, Letter};
use crate::login;
use crate::oidc::Trouble;

const NAME: &str = "mail";
const WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    /// Safe from the first byte. Usually port 465.
    #[default]
    Tls,
    /// Safe after the first words, or nothing is sent. Usually port 587.
    Starttls,
    /// Not safe. Only for a mail server on the same computer.
    None,
}

/// The variables that start with `RAFF__MAIL__`, and also what is in the database.
#[derive(Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct MailServer {
    pub host: String,
    /// Without one the usual one.
    pub port: Option<u16>,
    pub security: Security,
    /// Nothing if the server asks for no login.
    pub user: String,
    /// Never comes back out of Raff. Without one, the one from before stays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// The address that people see as the sender.
    pub from: String,
}

impl MailServer {
    fn port(&self) -> u16 {
        self.port.unwrap_or(match self.security {
            Security::Tls => 465,
            Security::Starttls => 587,
            Security::None => 25,
        })
    }

    /// Ready to send, but it knocks only with the first mail.
    fn open(self) -> Result<Open, Problem> {
        let sender = address(&self.from).map_err(|why| Problem::All(why.why()))?;
        let smtp = match self.security {
            Security::Tls => Smtp::relay(&self.host),
            Security::Starttls => Smtp::starttls_relay(&self.host),
            Security::None => Ok(Smtp::builder_dangerous(&self.host)),
        };
        let mut smtp = smtp.map_err(|error| Problem::All(Trouble::from(error).0))?;
        smtp = smtp.port(self.port()).timeout(Some(WAIT));
        if !self.user.is_empty() {
            let password = self.password.clone().unwrap_or_default();
            smtp = smtp.credentials(Credentials::new(self.user.clone(), password));
        }
        let from = Mailbox::new(Some("Raff".into()), sender);
        Ok(Open { smtp: smtp.build(), from, server: self })
    }
}

type Smtp = AsyncSmtpTransport<Tokio1Executor>;

/// A mail server that takes one mail after the other without a new connection for each.
pub struct Open {
    smtp: Smtp,
    from: Mailbox,
    server: MailServer,
}

impl Open {
    async fn send(&self, name: &str, email: &str, letter: &Letter) -> Result<(), Problem> {
        let to = Mailbox::new(Some(name.into()), address(email)?);
        let body = MultiPart::alternative_plain_html(letter.text(), letter.html());
        let mail = Message::builder().from(self.from.clone()).to(to).subject(&letter.title);
        let mail = mail.multipart(body);
        let mail = mail.map_err(|error| Problem::OnlyThis(Trouble::from(error).0))?;
        let sent = tokio::time::timeout(2 * WAIT, self.smtp.send(mail)).await;
        match sent {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) if is_about_all(&error) => Err(Problem::All(self.server.why(error))),
            Ok(Err(error)) => Err(Problem::OnlyThis(Trouble::from(error).0)),
            Err(_) => Err(Problem::All("The mail server does not answer.".into())),
        }
    }
}

impl MailServer {
    /// The usual mistakes in plain words, everything else as the server says it.
    fn why(&self, error: lettre::transport::smtp::Error) -> String {
        let (host, port) = (&self.host, self.port());
        let is_login = is_login(&error);
        let Trouble(why) = error.into();
        if is_login {
            format!("The mail server does not take this user name and password. {why}")
        } else if why.contains("lookup address") {
            format!("There is no server called {host}.")
        } else if why.contains("refused") {
            format!("Nobody answers at {host}, port {port}.")
        } else {
            why
        }
    }
}

fn is_login(error: &lettre::transport::smtp::Error) -> bool {
    error.status().is_some_and(|code| ["530", "534", "535"].contains(&&*code.to_string()))
}

/// No answer, too busy, or it wants another login. Everything else is about this one address, such as
/// one that does not exist, or whose mailbox is full.
fn is_about_all(error: &lettre::transport::smtp::Error) -> bool {
    let busy = |code: String| ["421", "454"].contains(&&*code);
    is_login(error) || error.status().is_none_or(|code| busy(code.to_string()))
}

fn address(email: &str) -> Result<Address, Problem> {
    let wrong = || Problem::OnlyThis(format!("{email:?} is no address for mails."));
    email.trim().parse().map_err(|_| wrong())
}

/// Why a mail was not sent.
#[derive(Debug)]
pub enum Problem {
    /// Another one may still work.
    OnlyThis(String),
    /// The mail server is wrong or not there, so all others fail too.
    All(String),
}

impl Problem {
    pub fn why(self) -> String {
        match self {
            Self::OnlyThis(why) | Self::All(why) => why,
        }
    }
}

/// Sends mails with whatever server is set right now.
#[derive(Clone)]
pub struct Post {
    vault: Vault,
    /// From environment variables.
    fixed: Option<Arc<MailServer>>,
    /// Why the last mail was not sent.
    trouble: Arc<Mutex<Option<String>>>,
}

impl Post {
    pub fn new(vault: Vault, env: MailServer) -> Self {
        let fixed = (!env.host.is_empty()).then(|| Arc::new(env));
        Self { vault, fixed, trouble: Arc::default() }
    }

    /// Nothing if there is none.
    pub async fn server(&self, db: &Db) -> ApiResult<Option<MailServer>> {
        if let Some(fixed) = &self.fixed {
            return Ok(Some(MailServer::clone(fixed)));
        }
        let Some(mut server) = settings::get::<MailServer>(db, NAME).await? else {
            return Ok(None);
        };
        let locked = server.password.and_then(|locked| BASE64_STANDARD.decode(locked).ok());
        server.password = locked.and_then(|locked| self.vault.unlock(NAME, &locked));
        Ok(Some(server))
    }

    /// Nothing if there is no mail server.
    pub async fn open(&self, db: &Db) -> ApiResult<Option<Result<Open, Problem>>> {
        let Some(server) = self.server(db).await? else { return Ok(None) };
        let open = server.open();
        if let Err(problem) = &open {
            self.remember(Some(problem));
        }
        Ok(Some(open))
    }

    pub async fn send(
        &self,
        server: &Open,
        (name, email): (&str, &str),
        letter: &Letter,
    ) -> Result<(), Problem> {
        let sent = server.send(name, email, letter).await;
        self.remember(sent.as_ref().err());
        sent
    }

    /// Why it did not work, for admins.
    fn remember(&self, problem: Option<&Problem>) {
        let why = problem.map(|(Problem::OnlyThis(why) | Problem::All(why))| why.clone());
        if let Some(why) = &why {
            tracing::warn!(why, "cannot send a mail");
        }
        *self.trouble.lock().unwrap_or_else(PoisonError::into_inner) = why;
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MailSettings {
    /// Without its password. Nothing if there is none.
    server: Option<MailServer>,
    /// It comes from environment variables. Only there can it be changed.
    is_fixed: bool,
    /// Why the last mail was not sent.
    #[serde(serialize_with = "crate::languages::said")]
    trouble: Option<String>,
}

#[get("/api/admin/mail")]
async fn mail_settings(
    State(db): State<Db>,
    State(post): State<Post>,
    _: Admin,
) -> ApiResult<Json<MailSettings>> {
    let server = post.server(&db).await?.map(|it| MailServer { password: None, ..it });
    let trouble = post.trouble.lock().unwrap_or_else(PoisonError::into_inner).clone();
    Ok(Json(MailSettings { server, is_fixed: post.fixed.is_some(), trouble }))
}

/// Takes this mail server, if it can send a mail to me right now.
#[put("/api/admin/mail", timeout = none)]
async fn save_mail(
    State(db): State<Db>,
    State(post): State<Post>,
    Admin(me): Admin,
    Json(mut new): Json<MailServer>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    if post.fixed.is_some() {
        return Err(fixed());
    }
    for text in [&mut new.host, &mut new.user, &mut new.from] {
        *text = text.trim().into();
    }
    if new.host.is_empty() || new.host.contains(char::is_whitespace) {
        return Err(ApiError::bad_request("Please type the name of the mail server."));
    }
    let old = post.server(&db).await?;
    if new.password.as_ref().is_none_or(String::is_empty) {
        // Never to another server than the one it was for, and never without encryption.
        let is_same = |old: &MailServer| {
            (&old.host, &old.user, old.port()) == (&new.host, &new.user, new.port())
                && old.security == new.security
        };
        new.password = old.filter(is_same).and_then(|old| old.password);
    }
    if !new.user.is_empty() && new.password.is_none() {
        return Err(ApiError::bad_request("Please type the password again."));
    }
    let letter = letters::test(me.client.language, &login::address(&db).await?);
    let open = new.clone().open().map_err(not_sent)?;
    open.send(&me.session.name, &me.session.email, &letter).await.map_err(not_sent)?;
    let locked = new.password.as_deref().map(|password| {
        let locked = post.vault.lock(NAME, password);
        locked.ok_or_else(|| ApiError::internal("cannot lock the password of the mail server"))
    });
    new.password = locked.transpose()?.map(|locked| BASE64_STANDARD.encode(locked));
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    settings::set(&mut *tx, NAME, &new).await?;
    let detail = json!({ "host": new.host, "from": new.from });
    actions::add(&mut *tx, me.who(), actions::What::MailChanged, detail).await?;
    tx.commit().await?;
    *post.trouble.lock().unwrap_or_else(PoisonError::into_inner) = None;
    Ok(StatusCode::NO_CONTENT)
}

/// From now on nobody gets mails.
#[delete("/api/admin/mail")]
async fn remove_mail(
    State(db): State<Db>,
    State(post): State<Post>,
    Admin(me): Admin,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    if post.fixed.is_some() {
        return Err(fixed());
    }
    let mut tx = db.begin().await?;
    me.lock_as_admin(&mut tx).await?;
    settings::remove(&mut *tx, NAME).await?;
    actions::add(&mut *tx, me.who(), actions::What::MailRemoved, json!({})).await?;
    tx.commit().await?;
    *post.trouble.lock().unwrap_or_else(PoisonError::into_inner) = None;
    Ok(StatusCode::NO_CONTENT)
}

/// Sends a mail to me, to see whether it works.
#[post("/api/admin/mail/test", timeout = none)]
async fn test_mail(
    State(db): State<Db>,
    State(post): State<Post>,
    Admin(me): Admin,
) -> ApiResult<StatusCode> {
    let server = post.open(&db).await?;
    let server = server.ok_or_else(|| ApiError::conflict("There is no mail server yet."))?;
    let server = server.map_err(not_sent)?;
    let letter = letters::test(me.client.language, &login::address(&db).await?);
    let to = (&*me.session.name, &*me.session.email);
    post.send(&server, to, &letter).await.map_err(not_sent)?;
    Ok(StatusCode::NO_CONTENT)
}

fn not_sent(problem: Problem) -> ApiError {
    ApiError::bad_request(format!("The mail could not be sent. {}", problem.why()))
}
