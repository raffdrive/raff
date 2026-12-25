//! Who is asking? The database says so on every request, so a device that was logged out is out
//! with its very next request.

use std::net::{IpAddr, SocketAddr};

use axkit::axum::extract::{ConnectInfo, FromRequestParts};
use axkit::axum::http::{HeaderMap, header, request::Parts};
use axkit::prelude::*;
use axkit::utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use raff_core::{device, key};
use raff_db::{Db, actions, sessions};
use serde_json::json;
use uuid::Uuid;

/// Over https the browser protects this name: no other website of the same domain can set it.
const SAFE_COOKIE: &str = "__Host-raff";
/// For a Raff at home without https. Over https nobody believes this one.
const COOKIE: &str = "raff";
const DAY: time::Duration = time::Duration::DAY;

/// Somebody who is logged in. Every address that needs a login asks for this.
pub struct LoggedIn {
    pub session: sessions::Session,
    pub client: Client,
}

impl LoggedIn {
    /// Before something that would give a thief at an open laptop the whole account.
    pub fn must_be_confirmed(&self) -> ApiResult<()> {
        let again = || ApiError::new(StatusCode::PRECONDITION_REQUIRED, "Please log in again.");
        self.session.confirmed.then_some(()).ok_or_else(again)
    }

    pub fn who(&self) -> actions::Who {
        actions::Who {
            person: Some(self.session.person),
            session: Some(self.session.id),
            ip: Some(self.client.ip),
        }
    }
}

/// An admin who is logged in.
pub struct Admin(pub LoggedIn);

impl<S: Send + Sync> FromRequestParts<S> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let me = LoggedIn::from_request_parts(parts, state).await?;
        let refused = || ApiError::forbidden("Only an admin can do this.");
        me.session.is_admin.then_some(Self(me)).ok_or_else(refused)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for LoggedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let State(db) = State::<Db>::from_request_parts(parts, state).await?;
        let client = Client::from_request_parts(parts, state).await?;
        let jar = CookieJar::from_headers(&parts.headers);
        let logged_out = || ApiError::unauthorized("Please log in.");
        let key = jar.get(client.cookie()).ok_or_else(logged_out)?;
        let session = sessions::check(&db, &key::fingerprint(key.value()), client.ip).await?;
        let session = session.ok_or_else(logged_out)?;
        if session.write_use {
            sessions::used(&db, session.id, client.ip).await?;
        }
        Ok(Self { session, client })
    }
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
        let host = text(header::HOST).unwrap_or_default();
        let same_computer = ["localhost", "127.", "[::1]"].iter().any(|h| host.starts_with(h));
        Ok(Self {
            ip: real_ip(peer.ip(), &parts.headers, proxies),
            user_agent: text(header::USER_AGENT).unwrap_or_default().chars().take(300).collect(),
            // Browsers send this line only over https, and to the same computer. Every browser that
            // can show our website does, and no website can change it.
            https: parts.headers.contains_key("sec-fetch-site") && !same_computer,
            origin: text(header::ORIGIN).map(Into::into),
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
    let lines = headers.get_all("x-forwarded-for").iter().filter_map(|line| line.to_str().ok());
    let told: Vec<_> = lines.flat_map(|line| line.split(',')).collect();
    let told = told.len().checked_sub(proxies.max(1)).and_then(|at| told.get(at));
    match told.and_then(|ip| ip.trim().parse::<IpAddr>().ok()) {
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

/// Logs this browser in. If it was logged in before, that ends. `is_fresh`: they just proved who
/// they are, and not some time ago at the SSO.
pub async fn log_in(
    db: &Db,
    jar: CookieJar,
    client: &Client,
    person: Uuid,
    method: sessions::Method,
    is_fresh: bool,
) -> ApiResult<CookieJar> {
    let key = key::new()?;
    let name = device::name(&client.user_agent);
    let mut tx = db.begin().await?;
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
    let session = session.ok_or_else(|| ApiError::forbidden("This account is switched off."))?;
    if let Some(old) = jar.get(client.cookie()) {
        sessions::end_key(&mut *tx, &key::fingerprint(old.value())).await?;
    }
    let who = actions::Who { person: Some(person), session: Some(session), ip: Some(client.ip) };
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
async fn logout(State(db): State<Db>, client: Client, jar: CookieJar) -> ApiResult<CookieJar> {
    let Some(old) = jar.get(client.cookie()) else { return Ok(jar) };
    let mut tx = db.begin().await?;
    if let Some((person, session)) =
        sessions::end_key(&mut *tx, &key::fingerprint(old.value())).await?
    {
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
    Ok(Json(sessions::list(&db, me.session.person, me.session.id).await?))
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
