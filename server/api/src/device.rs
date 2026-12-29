//! Who is asking? The database says so on every request, so a device that was logged out is out
//! with its very next request.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axkit::axum::extract::{ConnectInfo, FromRequestParts};
use axkit::axum::http::{HeaderMap, header, request::Parts};
use axkit::prelude::*;
use axkit::utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use raff_core::{device, key};
use raff_db::{Db, PgConnection, Tx, actions, codes, news, passkeys, people, sessions, sso};
use serde_json::json;
use sessions::Method;
use uuid::Uuid;

use crate::languages::{self, Language};

/// Over https the browser protects this name: no other website of the same domain can set it.
const SAFE_COOKIE: &str = "__Host-raff";
/// For a Raff at home without https. Over https nobody believes this one.
const COOKIE: &str = "raff";
const DAY: time::Duration = time::Duration::DAY;

/// What this server can do. It goes up by one whenever an app may need something new from it, so an
/// app can tell that a server is too old.
pub const API: u32 = 1;
/// The oldest app that this server still understands. It becomes `API` when something goes away that
/// apps used until then.
const OLDEST_APP: u32 = 1;
/// The header with the `API` that an app was made for. The website has none, it comes from here.
const APP: &str = "raff-app";

/// Somebody who is logged in. Every address that needs a login asks for this.
pub struct LoggedIn {
    pub session: sessions::Session,
    pub client: Client,
}

impl LoggedIn {
    /// Whoever can start programs on the server may do everything there, in the name of everybody.
    pub fn on_the_server(person: Uuid) -> Self {
        let client = Client {
            ip: Ipv4Addr::LOCALHOST.into(),
            user_agent: String::new(),
            https: false,
            origin: None,
            language: Language::ENGLISH,
        };
        let session = sessions::Session {
            id: Uuid::nil(),
            person,
            name: String::new(),
            email: String::new(),
            is_admin: false,
            confirmed: false,
            write_use: false,
        };
        Self { session, client }
    }

    /// Before something that would give a thief at an open laptop the whole account.
    pub fn must_be_confirmed(&self) -> ApiResult<()> {
        let again = || ApiError::new(StatusCode::PRECONDITION_REQUIRED, "Please log in again.");
        self.session.confirmed.then_some(()).ok_or_else(again)
    }

    /// Before changing how I log in. Until this transaction ends nobody else changes that, and this
    /// device is really still logged in.
    pub async fn lock(&self, tx: &mut PgConnection) -> ApiResult<()> {
        let is_in = people::lock(&mut *tx, self.session.person).await?
            && sessions::is_in(tx, self.session.id).await?;
        is_in.then_some(()).ok_or_else(logged_out)
    }

    /// Before changing something as an admin that took a moment to prepare. Until this transaction
    /// ends they stay an admin.
    pub async fn lock_as_admin(&self, tx: &mut PgConnection) -> ApiResult<()> {
        let is_admin = people::lock_admins(&mut *tx).await?.contains(&self.session.person)
            && sessions::is_in(tx, self.session.id).await?;
        is_admin.then_some(()).ok_or_else(only_admins)
    }

    pub fn who(&self) -> actions::Who {
        actions::Who {
            person: Some(self.session.person),
            session: Some(self.session.id).filter(|id| !id.is_nil()),
            ip: Some(self.client.ip),
        }
    }
}

fn logged_out() -> ApiError {
    ApiError::unauthorized("Please log in.")
}

fn only_admins() -> ApiError {
    ApiError::forbidden("Only an admin can do this.")
}

pub fn only_sso() -> ApiError {
    ApiError::forbidden("This server only allows login with the SSO.")
}

/// An admin who is logged in.
pub struct Admin(pub LoggedIn);

impl<S: Send + Sync> FromRequestParts<S> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let me = LoggedIn::from_request_parts(parts, state).await?;
        me.session.is_admin.then_some(Self(me)).ok_or_else(only_admins)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for LoggedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let State(db) = State::<Db>::from_request_parts(parts, state).await?;
        let client = Client::from_request_parts(parts, state).await?;
        let key = shown_key(&parts.headers, &client).ok_or_else(logged_out)?;
        let session = sessions::check(&db, &key::fingerprint(&key), client.ip, false).await?;
        let session = session.ok_or_else(logged_out)?;
        if session.write_use {
            sessions::used(&db, session.id, client.ip).await?;
            people::reads(&db, session.person, client.language.name()).await?;
        }
        Ok(Self { session, client })
    }
}

/// The key that a device shows: a browser as a cookie, an app in a header. No website can send that
/// header for somebody else.
fn shown_key(headers: &HeaderMap, client: &Client) -> Option<String> {
    if let Some(header) = headers.get(header::AUTHORIZATION) {
        return Some(header.to_str().ok()?.strip_prefix("Bearer ")?.into());
    }
    Some(CookieJar::from_headers(headers).get(client.cookie())?.value().into())
}

impl axkit::Security for LoggedIn {
    const NAME: &'static str = "device";
    fn scheme() -> SecurityScheme {
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(SAFE_COOKIE)))
    }
}

impl axkit::Security for Admin {
    const NAME: &'static str = LoggedIn::NAME;
    fn scheme() -> SecurityScheme {
        LoggedIn::scheme()
    }
}

/// Where a request comes from.
#[derive(Debug, Clone)]
pub struct Client {
    pub ip: IpAddr,
    pub user_agent: String,
    /// The browser talks https, at least with the proxy in front of us.
    pub https: bool,
    /// The address in the browser, such as `https://files.example.com`. Only known when something
    /// is sent, not when a page is opened.
    pub origin: Option<String>,
    /// In which they read, as far as Raff has it.
    pub language: Language,
}

impl Client {
    fn cookie(&self) -> &'static str {
        if self.https { SAFE_COOKIE } else { COOKIE }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Client {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let ConnectInfo(peer) = ConnectInfo::<SocketAddr>::from_request_parts(parts, state).await?;
        let State(proxies) = State::<Proxies>::from_request_parts(parts, state).await?;
        let text = |name| parts.headers.get(name).and_then(|value| value.to_str().ok());
        let app = parts.headers.get(APP).and_then(|value| value.to_str().ok()?.parse().ok());
        if app.is_some_and(|app: u32| app < OLDEST_APP) {
            return Err(ApiError::new(
                StatusCode::UPGRADE_REQUIRED,
                "This app is too old for this server. Please update the app.",
            ));
        }
        let host = text(header::HOST).unwrap_or_default();
        let same_computer = ["localhost", "127.", "[::1]"].iter().any(|h| host.starts_with(h));
        Ok(Self {
            ip: real_ip(peer.ip(), &parts.headers, proxies),
            user_agent: text(header::USER_AGENT).unwrap_or_default().chars().take(300).collect(),
            // Browsers send this line only over https, and to the same computer. Every browser that
            // can show our website does, and no website can change it.
            https: parts.headers.contains_key("sec-fetch-site") && !same_computer,
            origin: text(header::ORIGIN).map(Into::into),
            language: Language::of(&parts.headers),
        })
    }
}

/// How many proxies are in front of Raff.
#[derive(Clone, Copy)]
pub struct Proxies(pub usize);

/// Behind a proxy every request seems to come from the proxy. Each proxy adds the address it saw to
/// the end of a header. Anybody can send that header too, so only as many entries count as there
/// are proxies, and only if the sender is in our own network.
fn real_ip(peer: IpAddr, headers: &HeaderMap, Proxies(proxies): Proxies) -> IpAddr {
    let peer = peer.to_canonical();
    // A sender can put anything into it. That must not hide what the proxy added after it.
    let lines = headers.get_all("x-forwarded-for").iter();
    let told: Vec<_> =
        lines.flat_map(|line| line.as_bytes().split(|&letter| letter == b',')).collect();
    let told = told.len().checked_sub(proxies.max(1)).and_then(|at| told.get(at));
    match told.and_then(|ip| str::from_utf8(ip).ok()?.trim().parse::<IpAddr>().ok()) {
        Some(told) if proxies > 0 && is_our_network(peer) => told.to_canonical(),
        _ => peer,
    }
}

fn is_our_network(ip: IpAddr) -> bool {
    match ip {
        // 100.64.0.0/10 is what Tailscale and other private networks use.
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || matches!(v4.octets(), [100, second, ..] if second & 0b1100_0000 == 64)
        }
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local(),
    }
}

/// What somebody showed to get in.
pub enum Proof {
    /// The fingerprint of the saved password that was right, and whether an authenticator code was too.
    Password { hash: [u8; 32], with_code: bool },
    /// The ID of the passkey.
    Passkey(Uuid),
    /// Who they are there. `is_fresh`: they just proved it, and not some time ago.
    Sso { provider: Uuid, subject: String, is_fresh: bool },
}

impl Proof {
    /// Checking a password or asking an SSO takes a moment. Is it still a way in for this person?
    async fn still_counts(&self, tx: &mut PgConnection, person: Uuid) -> ApiResult<bool> {
        Ok(match self {
            Self::Password { hash, with_code } => {
                let now = people::password_hash(&mut *tx, person).await?;
                now.is_some_and(|now| key::fingerprint(&now) == *hash)
                    && (*with_code || codes::secret(tx, person).await?.is_none())
            }
            Self::Passkey(id) => passkeys::list(tx, person).await?.iter().any(|key| key.id == *id),
            Self::Sso { provider, subject, .. } => sso::known(tx, *provider, subject)
                .await?
                .is_some_and(|known| known.person == person),
        })
    }
}

/// Logs this browser in, together with everything else in `tx`. If it was logged in before, that
/// ends.
pub async fn log_in(
    mut tx: Tx,
    jar: CookieJar,
    client: &Client,
    person: Uuid,
    proof: Proof,
) -> ApiResult<CookieJar> {
    let key = key::new()?;
    let name = device::name(&client.user_agent);
    if !matches!(proof, Proof::Sso { .. }) && sso::is_only(&mut *tx).await? {
        return Err(only_sso());
    }
    if !people::lock(&mut *tx, person).await? || !proof.still_counts(&mut tx, person).await? {
        return Err(ApiError::forbidden("This account or login method is disabled."));
    }
    let (method, is_fresh) = match proof {
        Proof::Password { .. } => (Method::Password, true),
        Proof::Passkey(_) => (Method::Passkey, true),
        Proof::Sso { is_fresh, .. } => (Method::Sso, is_fresh),
    };
    let new = sessions::New {
        person,
        key_hash: &key::fingerprint(&key),
        kind: sessions::Kind::Web,
        method,
        is_fresh,
        name: &name,
        user_agent: &client.user_agent,
        ip: client.ip,
    };
    let session = sessions::start(&mut *tx, new).await?;
    people::reads(&mut *tx, person, client.language.name()).await?;
    if let Some(old) = jar.get(client.cookie()) {
        sessions::end_key(&mut *tx, &key::fingerprint(old.value())).await?;
    }
    let who = actions::Who { person: Some(person), session: Some(session), ip: Some(client.ip) };
    news::new_device(&mut *tx, person, session, &name, client.ip).await?;
    let detail = json!({ "device": name, "method": method });
    actions::add(&mut *tx, who, actions::What::Login, detail).await?;
    tx.commit().await?;
    Ok(jar.add(cookie(client.cookie(), key, 400 * DAY)))
}

/// Browsers forget a cookie after 400 days, so it is handed out again whenever the website opens.
pub fn renew(jar: CookieJar, client: &Client) -> CookieJar {
    let key = jar.get(client.cookie()).map(|old| old.value().to_owned());
    key.map(|key| cookie(client.cookie(), key, 400 * DAY)).into_iter().fold(jar, CookieJar::add)
}

/// Ties a login that is only half done to this browser.
pub fn step_cookie(client: &Client, key: String) -> Cookie<'static> {
    let name = if client.https { "__Host-raff-step" } else { "raff-step" };
    cookie(name, key, 10 * time::Duration::MINUTE)
}

fn cookie(name: &'static str, key: String, lasts: time::Duration) -> Cookie<'static> {
    Cookie::build((name, key))
        .path("/")
        .http_only(true)
        .secure(name.starts_with("__Host-"))
        .same_site(SameSite::Lax)
        .max_age(lasts)
        .build()
}

/// Logs this device out. Works without a login too, so an old cookie always goes away.
#[post("/api/logout")]
async fn logout(
    State(db): State<Db>,
    client: Client,
    headers: HeaderMap,
    jar: CookieJar,
) -> ApiResult<CookieJar> {
    let Some(old) = shown_key(&headers, &client) else { return Ok(jar) };
    let mut tx = db.begin().await?;
    if let Some((person, session)) = sessions::end_key(&mut *tx, &key::fingerprint(&old)).await? {
        let who =
            actions::Who { person: Some(person), session: Some(session), ip: Some(client.ip) };
        actions::add(&mut *tx, who, actions::What::Logout, json!({})).await?;
    }
    tx.commit().await?;
    Ok(jar.remove(cookie(client.cookie(), String::new(), DAY)))
}

/// My devices, last used first.
#[get("/api/devices")]
async fn devices(State(db): State<Db>, me: LoggedIn) -> ApiResult<Json<Vec<sessions::Device>>> {
    let mut devices = sessions::list(&db, me.session.person, me.session.id).await?;
    for it in devices.iter_mut().filter(|it| it.name == device::UNKNOWN) {
        it.name = languages::translated(device::UNKNOWN.to_owned());
    }
    Ok(Json(devices))
}

/// Logs one of my devices out.
#[delete("/api/devices/{id}")]
async fn end_device(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let device = sessions::end(&mut *tx, me.session.person, id).await?;
    let device = device.ok_or_else(|| ApiError::not_found("This device is not logged in."))?;
    let detail = json!({ "device": device });
    actions::add(&mut *tx, me.who(), actions::What::DeviceCancelled, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Logs all my devices out, except this one.
#[delete("/api/devices")]
async fn end_other_devices(State(db): State<Db>, me: LoggedIn) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let devices = sessions::end_others(&mut *tx, me.session.person, me.session.id).await?;
    if !devices.is_empty() {
        let detail = json!({ "devices": devices });
        actions::add(&mut *tx, me.who(), actions::What::DeviceCancelled, detail).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
