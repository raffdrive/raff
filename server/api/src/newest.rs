//! Which version this is, and whether there is a newer one.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axkit::prelude::*;
use reqwest::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::time::sleep;
use utoipa::ToSchema;

use crate::device::{Client as Asking, LoggedIn};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where everybody finds the new versions.
const HOME: &str = env!("CARGO_PKG_REPOSITORY");
const DAY: Duration = Duration::from_hours(24);
/// After an error, such as no way to the internet.
const LATER: Duration = Duration::from_hours(1);
const WAIT: Duration = Duration::from_secs(10);

/// Asks for the newest version once a day. The question says nothing but the version of this Raff.
#[derive(Clone, Default)]
pub struct Newest {
    /// The address to ask. Without one nobody asks.
    from: Option<Arc<str>>,
    found: Arc<Mutex<Option<Release>>>,
}

/// An app that has not changed keeps its version, so they can all be different.
#[derive(Clone)]
struct Release {
    server: Version,
    android: Version,
    iphone: Version,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    /// `.github/workflows/release.yml` writes there which apps belong to it.
    body: Option<String>,
}

impl Newest {
    pub fn at_home() -> Self {
        let api = HOME.replacen("https://github.com/", "https://api.github.com/repos/", 1);
        Self::from(format!("{api}/releases/latest"))
    }

    pub fn from(address: String) -> Self {
        Self { from: Some(address.into()), ..Self::default() }
    }

    pub async fn run(self) {
        let Some(from) = &self.from else { return };
        loop {
            let pause = match ask(from).await {
                Ok(newest) => {
                    *self.found.lock().unwrap_or_else(PoisonError::into_inner) = Some(newest);
                    DAY
                }
                Err(error) => {
                    tracing::info!(error, "cannot see whether there is a newer version");
                    LATER
                }
            };
            sleep(pause).await;
        }
    }
}

async fn ask(from: &str) -> Result<Release, String> {
    let http =
        Client::builder().timeout(WAIT).user_agent(concat!("Raff/", env!("CARGO_PKG_VERSION")));
    let http = http.build().map_err(|e| e.to_string())?;
    let answer = http.get(from).send().await.and_then(reqwest::Response::error_for_status);
    let answer = answer.map_err(|e| e.to_string())?.bytes().await.map_err(|e| e.to_string())?;
    let latest: Latest = serde_json::from_slice(&answer).map_err(|e| e.to_string())?;
    let server =
        Version::parse(latest.tag_name.trim_start_matches('v')).map_err(|e| e.to_string())?;
    let app = |name| {
        let (_, after) = latest.body.as_deref()?.split_once(name)?;
        Version::parse(after.split_whitespace().next()?).ok()
    };
    let [android, iphone] =
        ["Android app", "iPhone app"].map(|name| app(name).unwrap_or_else(|| server.clone()));
    Ok(Release { server, android, iphone })
}

#[derive(Deserialize, IntoParams)]
struct Asks {
    /// The version of the app that asks.
    app: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Versions {
    /// The one of this server.
    server: &'static str,
    /// Nothing if this server cannot or must not ask for it.
    newest: Option<NewestVersion>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct NewestVersion {
    version: String,
    /// The newest one of the app that asks. It can be older than that of the server.
    app: Option<String>,
    /// What is new in it.
    link: String,
    /// The server is older than that.
    for_server: bool,
    /// The app that asks is older than that.
    for_app: bool,
}

/// Which version this server has, and the newest one there is.
#[get("/api/version")]
async fn versions(
    _: LoggedIn,
    asking: Asking,
    State(newest): State<Newest>,
    Query(Asks { app }): Query<Asks>,
) -> Json<Versions> {
    let newest = newest.found.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let is_older = |version: &str, newest: &Version| {
        Version::parse(version).is_ok_and(|version| version < *newest)
    };
    let newest = newest.map(|Release { server, android, iphone }| {
        let newest_app = if asking.user_agent.contains("iPhone") { iphone } else { android };
        NewestVersion {
            link: format!("{HOME}/releases/tag/v{server}"),
            version: server.to_string(),
            for_server: is_older(VERSION, &server),
            for_app: app.as_deref().is_some_and(|app| is_older(app, &newest_app)),
            app: app.map(|_| newest_app.to_string()),
        }
    });
    Json(Versions { server: VERSION, newest })
}
