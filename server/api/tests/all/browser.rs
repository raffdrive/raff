use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

use axkit::axum::Router;
use axkit::axum::body::{Body, to_bytes};
use axkit::axum::extract::ConnectInfo;
use axkit::axum::http::{Request, StatusCode, header};
use raff_api::device::Proxies;
use raff_api::login::SetupCode;
use raff_db::{Db, testing};
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

pub const CODE: &str = "12345-abcde";

/// A new Raff with an empty database. Every answer is compared with the API description.
pub async fn raff() -> (Router, Db) {
    let db = testing::ready().await;
    let code = SetupCode(CODE.into());
    (raff_api::server(db.clone(), Proxies(1), code).check_responses().into_router(), db)
}

pub async fn person(db: &Db, name: &str) -> Uuid {
    raff_db::people::add(db, name, &format!("{name}@example.com"), false).await.unwrap()
}

/// One browser with its own cookies. Its fields can be changed to play somebody else.
pub struct Browser {
    raff: Router,
    pub cookies: HashMap<String, String>,
    /// The whole line of the last cookie it got.
    pub last_cookie: String,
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
            peer: [203, 0, 113, 7].into(),
            forwarded_for: None,
            origin: "https://files.example.com",
            sent_from: None,
        }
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
        let status = answer.status();
        let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }
}
