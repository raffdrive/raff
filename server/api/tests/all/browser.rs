use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

use axkit::axum::Router;
use axkit::axum::body::{Body, to_bytes};
use axkit::axum::extract::ConnectInfo;
use axkit::axum::http::{HeaderMap, Request, StatusCode, header};
use axum_extra::extract::cookie::CookieJar;
use raff_api::device::{Client, Proxies, log_in};
use raff_api::login::SetupCode;
use raff_core::vault::Vault;
use raff_db::{Db, sessions::Method, testing};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

pub const CODE: &str = "12345-abcde";

/// A new Raff with an empty database. Every answer is compared with the API description.
pub async fn raff() -> (Router, Db) {
    let db = testing::ready().await;
    let vault = Vault::open(env!("CARGO_TARGET_TMPDIR").as_ref()).unwrap();
    let raff = raff_api::server(db.clone(), vault, Proxies(1), SetupCode(CODE.into()));
    (raff.unwrap().check_responses().into_router(), db)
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
        }
    }

    /// Logs in without asking for a password.
    pub async fn logged_in(raff: &Router, db: &Db, person: Uuid) -> Self {
        let mut browser = Self::new(raff);
        let client = Client {
            ip: browser.peer,
            user_agent: "Mozilla/5.0 (Windows NT 10.0) Firefox/140.0".into(),
            https: true,
            origin: None,
        };
        let jar = CookieJar::from_headers(&HeaderMap::new());
        let jar = log_in(db, jar, &client, person, Method::Password, true).await.unwrap();
        let cookie = jar.iter().next().unwrap();
        browser.cookies.insert(cookie.name().into(), cookie.value().into());
        browser
    }

    pub async fn get(&mut self, path: &str) -> (StatusCode, Value) {
        self.send("GET", path, Value::Null).await
    }

    pub async fn send(&mut self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let cookies: Vec<_> = self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .extension(ConnectInfo(SocketAddr::new(self.peer, 40000)))
            .header(header::HOST, self.origin.split_once("://").unwrap().1)
            .header(header::USER_AGENT, "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0")
            .header(header::COOKIE, cookies.join("; "));
        if method != "GET" {
            request = request.header(header::ORIGIN, self.sent_from.unwrap_or(self.origin));
        }
        if self.origin.starts_with("https") {
            request = request.header("sec-fetch-site", "same-origin");
        }
        if let Some(ip) = self.forwarded_for {
            request = request.header("x-forwarded-for", ip);
        }
        let body = if body.is_null() {
            Body::empty()
        } else {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        };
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
        let status = answer.status();
        let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }
}
