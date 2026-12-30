//! The version of this Raff and the newest one, with a GitHub that knows only one release.

use std::time::Duration;

use axkit::axum::Router;
use axkit::axum::http::StatusCode;
use axkit::axum::routing::get;
use raff_api::Env;
use raff_api::looking::Looking;
use raff_api::newest::Newest;
use raff_api::scanning::Scanning;
use raff_core::cache::Cache;
use raff_core::helper::Models;
use raff_db::testing;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, owner, raff, start_env};

/// What a Raff says after it asked for the newest version.
async fn after(answer: &'static str, app: &str) -> Value {
    let releases = Router::new().route("/latest", get(async move || answer));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let newest = Newest::from(format!("http://{}/latest", listener.local_addr().unwrap()));
    tokio::spawn(async { axkit::axum::serve(listener, releases).await });
    let asking = tokio::spawn(newest.clone().run());
    let db = testing::ready().await;
    let looking = Looking::new(Cache::new("/no-cache".into(), 0), None, Models::default());
    let env = Env { newest: newest.clone(), ..Env::default() };
    let mut sam = owner(&start_env(&db, env, Scanning::with(None), looking).await).await;
    let known = async {
        loop {
            let (status, versions) = sam.get(&format!("/api/version?app={app}")).await;
            assert_eq!(status, StatusCode::OK);
            if !versions["newest"].is_null() {
                return versions;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    let versions = timeout(Duration::from_secs(2), known).await;
    asking.abort();
    versions.unwrap_or_default()
}

#[tokio::test]
async fn a_newer_version_is_out() {
    let versions =
        after(r#"{ "tag_name": "v99.10.0", "html_url": "https://x.example" }"#, "99.9.1");
    let versions = versions.await;
    assert_eq!(versions["server"], env!("CARGO_PKG_VERSION"));
    let newest = &versions["newest"];
    assert_eq!(newest["version"], "99.10.0");
    assert_eq!(newest["link"], "https://github.com/raffdrive/raff/releases/tag/v99.10.0");
    assert_eq!([&newest["forServer"], &newest["forApp"]], [true, true]);
}

#[tokio::test]
async fn this_is_the_newest_version() {
    let versions =
        after(concat!(r#"{ "tag_name": "v"#, env!("CARGO_PKG_VERSION"), r#"" }"#), "0.0.9");
    let newest = &versions.await["newest"];
    assert_eq!([&newest["forServer"], &newest["forApp"]], [false, true]);
}

#[tokio::test]
async fn a_strange_answer_changes_nothing() {
    assert_eq!(after(r#"{ "tag_name": "../../bad" }"#, "0.1.0").await, Value::Null);
}

#[tokio::test]
async fn only_for_those_who_are_logged_in() {
    let (raff, _) = raff().await;
    let mut sam = owner(&raff).await;
    let versions = json!({ "server": env!("CARGO_PKG_VERSION"), "newest": null });
    assert_eq!(sam.get("/api/version").await, (StatusCode::OK, versions));
    assert_eq!(Browser::new(&raff).get("/api/version").await.0, StatusCode::UNAUTHORIZED);
}
