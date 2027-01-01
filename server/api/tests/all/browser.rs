use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

use axkit::axum::Router;
use axkit::axum::body::{Body, Bytes, to_bytes};
use axkit::axum::extract::ConnectInfo;
use axkit::axum::http::{HeaderMap, HeaderName, Request, StatusCode, header};
use axkit::axum::response::Response;
use raff_api::device::Proxies;
use raff_api::drives::FixedLimit;
use raff_api::env::Sso;
use raff_api::login::SetupCode;
use raff_api::looking::Looking;
use raff_api::oidc::Oidc;
use raff_api::scanning::Scanning;
use raff_api::trash::KeepDays;
use raff_api::{Env, Storage, push};
use raff_core::{cache::Cache, disk::Disk, helper::Models, key, vault::Vault};
use raff_db::{Db, sessions, testing};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

pub const CODE: &str = "12345-abcde";

/// A new Raff with an empty database. Every answer is compared with the API description.
pub async fn raff() -> (Router, Db) {
    let db = testing::ready().await;
    (start(&db, &Sso::default()).await, db)
}

/// Starts Raff like the program does, with an SSO from environment variables.
pub async fn start(db: &Db, sso: &Sso) -> Router {
    start_with(db, sso, Scanning::with(None)).await
}

pub async fn start_with(db: &Db, sso: &Sso, scanning: Scanning) -> Router {
    start_looking(db, sso, scanning, blind()).await
}

/// Raff without the helper that looks into files.
pub fn blind() -> Looking {
    Looking::new(Cache::new("/no-cache".into(), 0), None, Models::default())
}

pub async fn start_looking(db: &Db, sso: &Sso, scanning: Scanning, looking: Looking) -> Router {
    let env = Env { sso: sso.clone(), push: push::Rules { local: true }, ..Env::default() };
    start_env(db, env, scanning, looking).await
}

pub async fn start_env(db: &Db, env: Env, scanning: Scanning, looking: Looking) -> Router {
    start_ports(db, env, scanning, looking, Proxies(1)).await.0
}

/// The port for everything, and the one for public links.
pub async fn start_ports(
    db: &Db,
    env: Env,
    scanning: Scanning,
    looking: Looking,
    proxies: Proxies,
) -> (Router, Router) {
    let sso = &env.sso;
    let vault = Vault::open(env!("CARGO_TARGET_TMPDIR").as_ref()).unwrap();
    sso.start(db).await.unwrap();
    sso.keep_trying(db, &Oidc::new(vault.clone()).unwrap()).await;
    let code = SetupCode(CODE.into());
    let limit = FixedLimit(None);
    let storage = Storage { disk: disk(), keep: KeepDays(30), limit, scanning, looking };
    let raff = raff_api::server(db.clone(), vault, storage, proxies, code, env).unwrap();
    let links = raff.links.check_responses().into_router();
    (raff.everything.check_responses().into_router(), links)
}

/// All tests use the same folder. No two files in it have the same name.
pub fn disk() -> Disk {
    Disk::open(env!("CARGO_TARGET_TMPDIR").as_ref(), 0).unwrap()
}

pub const PASSWORD: &str = "correct horse battery";

pub fn sam(code: &str) -> Value {
    json!({ "code": code, "name": "Sam", "email": "Sam@example.com", "password": PASSWORD })
}

/// Sam sets Raff up and is its admin.
pub async fn owner(raff: &Router) -> Browser {
    let mut owner = Browser::new(raff);
    assert_eq!(owner.send("POST", "/api/setup", sam(CODE)).await.0, StatusCode::OK);
    owner
}

pub async fn person(db: &Db, name: &str) -> Uuid {
    let email = format!("{name}@example.com");
    raff_db::people::add(db, name, &email, false).await.unwrap().unwrap()
}

/// One browser with its own cookies. Its fields can be changed to play somebody else.
pub struct Browser {
    raff: Router,
    pub cookies: HashMap<String, String>,
    /// The whole line of the last cookie it got.
    pub last_cookie: String,
    /// Where the last answer sent it.
    pub location: String,
    pub peer: IpAddr,
    pub forwarded_for: Option<&'static str>,
    pub origin: &'static str,
    /// Another website that sends something to Raff.
    pub sent_from: Option<&'static str>,
    pub language: &'static str,
}

impl Browser {
    pub fn new(raff: &Router) -> Self {
        Self {
            raff: raff.clone(),
            cookies: HashMap::new(),
            last_cookie: String::new(),
            location: String::new(),
            peer: [203, 0, 113, 7].into(),
            forwarded_for: None,
            origin: "https://files.example.com",
            sent_from: None,
            language: "en",
        }
    }

    /// Logs in without asking for a password.
    pub async fn logged_in(raff: &Router, db: &Db, person: Uuid) -> Self {
        let mut browser = Self::new(raff);
        let key = key::new().unwrap();
        let new = sessions::New {
            person,
            key_hash: &key::fingerprint(&key),
            kind: sessions::Kind::Web,
            method: sessions::Method::Password,
            is_fresh: true,
            name: "Firefox on Windows",
            user_agent: "",
            ip: browser.peer,
        };
        sessions::start(db, new).await.unwrap();
        browser.cookies.insert("__Host-raff".into(), key);
        browser
    }

    /// The same browser, to do something else at the same time.
    pub fn again(&self) -> Self {
        Self { cookies: self.cookies.clone(), ..Self::new(&self.raff) }
    }

    pub fn raff(&self) -> Router {
        self.raff.clone()
    }

    pub async fn get(&mut self, path: &str) -> (StatusCode, Value) {
        self.send("GET", path, Value::Null).await
    }

    pub async fn send(&mut self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let (headers, body) = if body.is_null() {
            (&[][..], Body::empty())
        } else {
            (&[("content-type", "application/json")][..], Body::from(body.to_string()))
        };
        let (status, _, body) = self.ask(method, path, headers, body).await;
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    /// Any request, with any answer.
    pub async fn ask(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Body,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let (parts, body) = self.unread(method, path, headers, body).await.into_parts();
        (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap())
    }

    /// The same, but nobody has read the answer yet.
    pub async fn unread(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Body,
    ) -> Response {
        let cookies: Vec<_> = self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .extension(ConnectInfo(SocketAddr::new(self.peer, 40000)))
            .header(header::HOST, self.origin.split_once("://").unwrap().1)
            .header(header::USER_AGENT, "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0")
            .header(header::ACCEPT_LANGUAGE, self.language)
            .header(header::COOKIE, cookies.join("; "));
        if method != "GET" {
            request = request.header(header::ORIGIN, self.sent_from.unwrap_or(self.origin));
        }
        if self.origin.starts_with("https") {
            request = request.header("sec-fetch-site", "same-origin");
        }
        if let Some(ip) = self.forwarded_for {
            request = request.header("x-forwarded-for", ip.as_bytes());
        }
        for (name, value) in headers {
            // Instead of what every browser sends, not beside it.
            let name = HeaderName::try_from(*name).unwrap();
            request.headers_mut().unwrap().insert(name, value.parse().unwrap());
        }
        let answer = self.raff.clone().oneshot(request.body(body).unwrap()).await.unwrap();
        for line in answer.headers().get_all(header::SET_COOKIE) {
            let line = line.to_str().unwrap();
            let (name, value) = line.split(';').next().unwrap().split_once('=').unwrap();
            if line.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.into(), value.into());
                self.last_cookie = line.into();
            }
        }
        if let Some(location) = answer.headers().get(header::LOCATION) {
            self.location = location.to_str().unwrap().into();
        }
        answer
    }
}
