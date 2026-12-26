//! Getting the bytes back, all or in part.

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::{HeaderMap, StatusCode};
use raff_db::testing;
use serde_json::json;

use crate::browser::{Browser, person};
use crate::folders::ida;

impl Browser {
    pub async fn download(&mut self, file: &str) -> Bytes {
        let (status, headers, bytes) = self.part(file, &[]).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-length"], bytes.len().to_string());
        bytes
    }

    async fn part(&mut self, file: &str, asked: &[(&str, &str)]) -> (StatusCode, HeaderMap, Bytes) {
        self.ask("GET", &format!("/api/files/{file}/content"), asked, Body::empty()).await
    }

    async fn upload_one(&mut self, folder: &str, name: &str, bytes: &str) -> String {
        self.upload(folder, &[(name, bytes)]).await[0]["id"].as_str().unwrap().into()
    }
}

#[tokio::test]
async fn it_comes_back_as_it_was() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let big = "0123456789".repeat(100_000);
    let files = [("empty", ""), ("small", "hello"), ("big", &big), ("last", "end")];
    let saved = ida.upload(&top, &files).await;
    for (n, (name, bytes)) in files.iter().enumerate() {
        assert_eq!(ida.download(saved[n]["id"].as_str().unwrap()).await, bytes, "{name}");
    }
}

#[tokio::test]
async fn only_a_part_of_it() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    ida.upload_one(&top, "before", "something else").await;
    let file = ida.upload_one(&top, "ten", "0123456789").await;
    let empty = ida.upload_one(&top, "empty", "").await;
    for (range, bytes, place) in [
        ("bytes=0-0", "0", "bytes 0-0/10"),
        ("bytes=3-5", "345", "bytes 3-5/10"),
        ("bytes=7-", "789", "bytes 7-9/10"),
        ("bytes=-2", "89", "bytes 8-9/10"),
        ("bytes=5-1000", "56789", "bytes 5-9/10"),
    ] {
        let (status, headers, part) = ida.part(&file, &[("range", range)]).await;
        assert_eq!((status, &part[..]), (StatusCode::PARTIAL_CONTENT, bytes.as_bytes()), "{range}");
        assert_eq!(headers["content-range"], place);
        assert_eq!(headers["content-length"], bytes.len().to_string());
    }
    // What makes no sense, or asks for several parts, gets all of it.
    for range in ["bytes=x", "lines=1-2", "bytes=0-1,4-5"] {
        assert_eq!(ida.part(&file, &[("range", range)]).await.0, StatusCode::OK, "{range}");
    }
    for (file, range) in [(&file, "bytes=10-"), (&empty, "bytes=0-")] {
        let (status, headers, _) = ida.part(file, &[("range", range)]).await;
        assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
        assert!(headers["content-range"].to_str().unwrap().starts_with("bytes */"));
    }
}

#[tokio::test]
async fn it_changed_in_between() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let file = ida.upload_one(&top, "a", "old old old").await;
    let (_, headers, _) = ida.part(&file, &[]).await;
    let old = headers["etag"].to_str().unwrap().to_owned();
    let go_on = [("range", "bytes=4-"), ("if-range", &old)];
    assert_eq!(ida.part(&file, &go_on).await.0, StatusCode::PARTIAL_CONTENT);
    let again = ida.part(&file, &[("if-none-match", &old)]).await;
    assert_eq!((again.0, again.2.len()), (StatusCode::NOT_MODIFIED, 0));

    ida.upload(&top, &[("a", "new new new")]).await;
    let (status, _, bytes) = ida.part(&file, &go_on).await;
    assert_eq!((status, &bytes[..]), (StatusCode::OK, &b"new new new"[..]), "never half and half");
    assert_eq!(ida.part(&file, &[("if-none-match", &old)]).await.0, StatusCode::OK);

    // The old version is still there.
    let old = testing::ids(&db, "select id from versions where replaced_at is not null").await;
    let old = format!("/api/files/{file}/content?version={}", old[0]);
    let (_, _, bytes) = ida.ask("GET", &old, &[], Body::empty()).await;
    assert_eq!(&bytes[..], b"old old old");
    let other = ida.upload_one(&top, "b", "x").await;
    let (status, ..) = ida.ask("GET", &old.replace(&file, &other), &[], Body::empty()).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a version of another file");
}

#[tokio::test]
async fn it_never_runs_as_a_page_of_raff() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let page = "<script>alert(1)</script>";
    let file = ida.upload_one(&top, "صورة \"1\";\n.html", page).await;
    let (_, headers, _) = ida.part(&file, &[]).await;
    assert_eq!(headers["content-type"], "application/octet-stream");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["content-security-policy"], "sandbox; default-src 'none'");
    assert_eq!(headers["cache-control"], "private, no-cache");
    let name = "attachment; filename*=UTF-8''%D8%B5%D9%88%D8%B1%D8%A9%20%221%22%3B%0A.html";
    assert_eq!(headers["content-disposition"], name);

    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    assert_eq!(leo.part(&file, &[]).await.0, StatusCode::NOT_FOUND);
    let mut nobody = Browser::new(&ida.raff());
    assert_eq!(nobody.part(&file, &[]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(ida.part(&top, &[]).await.0, StatusCode::NOT_FOUND, "a folder");
    assert_eq!(ida.change(&file, json!({ "name": "b" })).await, StatusCode::NO_CONTENT);
}
