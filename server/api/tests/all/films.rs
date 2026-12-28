//! Films that no browser plays, played from any moment on.

use std::fs;
use std::process::Command;
use std::thread::available_parallelism;
use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::{HeaderMap, StatusCode, header};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, owner, person};
use crate::folders::allow;
use crate::looking::lit;

/// So many seconds of an old film.
fn film(seconds: &str) -> Vec<u8> {
    let file = tempfile::Builder::new().suffix(".avi").tempfile().unwrap();
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=640x480:rate=25"]);
    ffmpeg.args(["-f", "lavfi", "-i", "sine", "-t", seconds, "-c:v", "mpeg4", "-c:a", "mp3"]);
    assert!(ffmpeg.arg(file.path()).status().unwrap().success());
    fs::read(file.path()).unwrap()
}

impl Browser {
    async fn film(&mut self, at: &str, item: &Value, more: &str) -> (StatusCode, HeaderMap, usize) {
        let path = format!("{at}/files/{}/film{more}", item["id"].as_str().unwrap());
        let compressed = [("accept-encoding", "gzip, br, zstd")];
        let (status, headers, film) = self.ask("GET", &path, &compressed, Body::empty()).await;
        if status == StatusCode::OK {
            assert_eq!(&film[4..8], b"ftyp", "as it is, and not compressed");
        }
        (status, headers, film.len())
    }
}

#[tokio::test]
async fn an_old_film_plays_from_any_moment() {
    let mut lit = lit().await;
    lit.ida.upload_bytes(&lit.top.clone(), "Summer 2003.avi", &film("4")).await;
    lit.ida.upload(&lit.top.clone(), &[("words.avi", "only words")]).await;
    let item = lit.item("Summer 2003.avi").await;
    let (status, headers, all) = lit.ida.film("/api", &item, "").await;
    assert_eq!(status, StatusCode::OK);
    let codecs = "video/mp4; codecs=\"avc1.640028, mp4a.40.2\"";
    assert_eq!(headers[header::CONTENT_TYPE], codecs);
    let seconds: f64 = headers["raff-seconds"].to_str().unwrap().parse().unwrap();
    assert!((seconds - 4.0).abs() < 0.1, "{seconds}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    let version = item["version"].as_str().unwrap();
    let (_, _, end) = lit.ida.film("/api", &item, &format!("?from=3&version={version}")).await;
    assert!(end > 1000 && end < all / 2, "{end} of {all}");

    let words = lit.item("words.avi").await;
    assert_eq!(lit.ida.film("/api", &words, "").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    for (more, wanted) in [
        ("?from=-1", StatusCode::BAD_REQUEST),
        ("?from=NaN", StatusCode::BAD_REQUEST),
        ("?version=00000000-0000-0000-0000-000000000000", StatusCode::NOT_FOUND),
    ] {
        assert_eq!(lit.ida.film("/api", &item, more).await.0, wanted, "{more}");
    }
}

#[tokio::test]
async fn only_who_may_open_the_file() {
    let mut lit = lit().await;
    for name in ["shared.avi", "secret.avi"] {
        lit.ida.upload_bytes(&lit.top.clone(), name, &film("1")).await;
    }
    let (shared, secret) = (lit.item("shared.avi").await, lit.item("secret.avi").await);
    let max = person(&lit.db, "max").await;
    let mut max = Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    assert_eq!(max.film("/api", &shared, "").await.0, StatusCode::NOT_FOUND);
    allow(&lit.db, "max", shared["id"].as_str().unwrap(), 10).await;
    assert_eq!(max.film("/api", &shared, "").await.0, StatusCode::OK);

    owner(&lit.ida.raff()).await;
    let path = format!("/api/items/{}/link", shared["id"].as_str().unwrap());
    let link = lit.ida.must("PUT", &path, json!({})).await;
    let key = link["address"].as_str().unwrap().split_once("/s#").unwrap().1;
    let mut stranger = Browser::new(&lit.ida.raff());
    let opened = stranger.must("POST", "/api/links/open", json!({ "key": key })).await;
    let at = format!("/api/links/{}", opened["id"].as_str().unwrap());
    assert_eq!(stranger.film(&at, &shared, "?from=0.5").await.0, StatusCode::OK);
    assert_eq!(stranger.film(&at, &secret, "").await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.film("/api", &shared, "").await.0, StatusCode::UNAUTHORIZED);
}

/// The programs that this one started and that still run.
fn working() -> usize {
    let us = std::process::id().to_string();
    let all = fs::read_dir("/proc").unwrap().filter_map(|it| {
        let stat = fs::read_to_string(it.ok()?.path().join("stat")).ok()?;
        let (name, rest) = stat.split_once(") ")?;
        let parent = rest.split(' ').nth(1)?;
        Some(parent == us && name.ends_with("(ffmpeg"))
    });
    all.filter(|is_ours| *is_ours).count()
}

/// Whoever closes the film or jumps somewhere else leaves nothing behind.
#[tokio::test]
async fn it_stops_when_nobody_watches() {
    let mut lit = lit().await;
    lit.ida.upload_bytes(&lit.top.clone(), "long.avi", &film("120")).await;
    let item = lit.item("long.avi").await;
    lit.looked().await;
    let path = format!("/api/files/{}/film", item["id"].as_str().unwrap());
    let answer = lit.ida.unread("GET", &path, &[], Body::empty()).await;
    assert_eq!(answer.status(), StatusCode::OK);
    sleep(Duration::from_secs(1)).await;
    assert_eq!(working(), 1, "it waits until somebody takes the next piece");
    drop(answer);
    let ended = async {
        while working() > 0 {
            sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(Duration::from_secs(5), ended).await.unwrap();
}

/// Somebody who has enough for the next minute, or who stopped the film, keeps nobody else waiting.
#[tokio::test]
async fn many_films_at_once() {
    let mut lit = lit().await;
    lit.ida.upload_bytes(&lit.top.clone(), "long.avi", &film("120")).await;
    let item = lit.item("long.avi").await;
    lit.looked().await;
    let path = format!("/api/files/{}/film", item["id"].as_str().unwrap());
    let at_once = (available_parallelism().unwrap().get() / 4).max(2);
    let mut open = Vec::new();
    for _ in 0..at_once + 2 {
        let one = lit.ida.unread("GET", &path, &[], Body::empty());
        let answer = timeout(Duration::from_secs(10), one).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        open.push(answer);
    }
}

/// 50 small pictures in rows of ten. They are made once.
#[tokio::test]
async fn what_happens_in_a_film() {
    let mut lit = lit().await;
    lit.ida.upload_bytes(&lit.top.clone(), "Summer 2003.avi", &film("4")).await;
    lit.ida.upload(&lit.top.clone(), &[("words.avi", "only words")]).await;
    let (item, words) = (lit.item("Summer 2003.avi").await, lit.item("words.avi").await);
    let at = |item: &Value| {
        let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap());
        format!("files/{id}/scenes?version={version}")
    };
    let path = format!("/api/{}", at(&item));
    let (status, headers, first) = lit.ida.ask("GET", &path, &[], Body::empty()).await;
    assert_eq!(
        (status, &headers[header::CONTENT_TYPE]),
        (StatusCode::OK, &"image/webp".parse().unwrap())
    );
    // Where a WebP says its size: one less than it is.
    let side = |at: usize| u16::from_le_bytes([first[at], first[at + 1]]) & 0x3fff;
    assert_eq!((side(26), side(28)), (10 * 240, 5 * 180));
    let begin = std::time::Instant::now();
    assert_eq!(lit.ida.ask("GET", &path, &[], Body::empty()).await.2, first);
    assert!(begin.elapsed() < Duration::from_millis(500), "it is not made again");

    let nothing = lit.ida.ask("GET", &format!("/api/{}", at(&words)), &[], Body::empty()).await;
    assert_eq!(nothing.0, StatusCode::NOT_FOUND);
    let max = person(&lit.db, "max").await;
    let mut max = Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    assert_eq!(max.ask("GET", &path, &[], Body::empty()).await.0, StatusCode::NOT_FOUND);
}
