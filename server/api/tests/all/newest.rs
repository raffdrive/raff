//! The version of this Raff and the newest one, with a GitHub that knows only one release.

use std::time::Duration;

use axkit::axum::Router;
use axkit::axum::body::Body;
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

const ANDROID: &str = "Raff/1.0 (Android 16)";
const IPHONE: &str = "Raff/1.0 (iPhone; iOS 18)";

/// What a Raff says to this phone after it asked for the newest version.
async fn after(answer: &'static str, phone: &str, app: &str) -> Value {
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
            let address = format!("/api/version?app={app}");
            let answer = sam.ask("GET", &address, &[("user-agent", phone)], Body::empty()).await;
            assert_eq!(answer.0, StatusCode::OK);
            let versions: Value = serde_json::from_slice(&answer.2).unwrap();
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
        after(r#"{ "tag_name": "v99.10.0", "html_url": "https://x.example" }"#, ANDROID, "99.9.1");
    let versions = versions.await;
    assert_eq!(versions["server"], env!("CARGO_PKG_VERSION"));
    let newest = &versions["newest"];
    assert_eq!(newest["version"], "99.10.0");
    assert_eq!(newest["link"], "https://github.com/raffdrive/raff/releases/tag/v99.10.0");
    assert_eq!([&newest["forServer"], &newest["forApp"]], [true, true]);
}

#[tokio::test]
async fn this_is_the_newest_version() {
    let versions = after(
        concat!(r#"{ "tag_name": "v"#, env!("CARGO_PKG_VERSION"), r#"" }"#),
        ANDROID,
        "0.0.9",
    );
    let newest = &versions.await["newest"];
    assert_eq!([&newest["forServer"], &newest["forApp"]], [false, true]);
}

#[tokio::test]
async fn an_app_that_did_not_change_is_not_old() {
    const RELEASE: &str = r#"{ "tag_name": "v99.3.0",
        "body": "Server 99.3.0 · Android app 99.2.0 · iPhone app 99.1.0\n\n## What's Changed" }"#;
    for (phone, app, newest_app, is_old) in [
        (ANDROID, "99.2.0", "99.2.0", false),
        (ANDROID, "99.1.0", "99.2.0", true),
        (IPHONE, "99.1.0", "99.1.0", false),
    ] {
        let newest = &after(RELEASE, phone, app).await["newest"];
        assert_eq!((&newest["version"], &newest["app"]), (&json!("99.3.0"), &json!(newest_app)));
        assert_eq!((&newest["forServer"], &newest["forApp"]), (&json!(true), &json!(is_old)));
    }
}

#[tokio::test]
async fn a_strange_answer_changes_nothing() {
    assert_eq!(after(r#"{ "tag_name": "../../bad" }"#, ANDROID, "0.1.0").await, Value::Null);
}

#[tokio::test]
async fn only_for_those_who_are_logged_in() {
    let (raff, _) = raff().await;
    let mut sam = owner(&raff).await;
    let versions = json!({ "server": env!("CARGO_PKG_VERSION"), "newest": null });
    assert_eq!(sam.get("/api/version").await, (StatusCode::OK, versions));
    assert_eq!(Browser::new(&raff).get("/api/version").await.0, StatusCode::UNAUTHORIZED);
}
