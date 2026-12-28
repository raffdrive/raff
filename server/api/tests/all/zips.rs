//! Several files and folders as one zip.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::{HeaderMap, StatusCode};
use raff_db::testing;
use serde_json::json;
use zip::ZipArchive;

use crate::browser::{Browser, person};
use crate::folders::{allow, ida};

pub const FORM: [(&str, &str); 1] = [("content-type", "application/x-www-form-urlencoded")];

impl Browser {
    async fn zip(&mut self, items: &[&str]) -> (StatusCode, HeaderMap, Bytes) {
        let form: Vec<_> = items.iter().map(|item| format!("item={item}")).collect();
        self.ask("POST", "/api/zip", &FORM, Body::from(form.join("&"))).await
    }
}

/// Every name in it, and the text of the files.
pub fn read(zip: &Bytes) -> BTreeMap<String, String> {
    let mut zip = ZipArchive::new(Cursor::new(zip)).unwrap();
    let mut files = BTreeMap::new();
    for n in 0..zip.len() {
        let mut file = zip.by_index(n).unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap(); // this checks its fingerprint too
        files.insert(file.name().unwrap().into_owned(), text);
    }
    files
}

fn files(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect()
}

#[tokio::test]
async fn a_folder_comes_with_everything_in_it() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "رحلة").await;
    ida.add_folder(&trip, "empty").await;
    let big = "0123456789".repeat(100_000);
    let inside = [("رحلة/day 1/boat.jpg", "boat"), ("رحلة/day 1/big", &big), ("رحلة/..\\a", "")];
    let saved = ida.upload(&top, &inside).await;
    ida.upload(&top, &[("not this", "")]).await;
    ida.upload(&top, &[("رحلة/deleted", "")]).await;
    let (_, list) = ida.get(&format!("/api/folders/{trip}")).await;
    let gone = list["items"].as_array().unwrap().iter().find(|it| it["name"] == "deleted").unwrap();
    ida.delete(gone["id"].as_str().unwrap()).await;

    let (status, headers, zip) = ida.zip(&[&trip]).await;
    assert_eq!(status, StatusCode::OK);
    let name = "attachment; filename*=UTF-8''%D8%B1%D8%AD%D9%84%D8%A9.zip";
    assert_eq!(headers["content-disposition"], name);
    let wanted = [
        ("رحلة/", ""),
        ("رحلة/..%5Ca", ""),
        ("رحلة/day 1/", ""),
        ("رحلة/day 1/big", &big),
        ("رحلة/day 1/boat.jpg", "boat"),
        ("رحلة/empty/", ""),
    ];
    assert_eq!(read(&zip), files(&wanted));
    let boat = saved[0]["id"].as_str().unwrap();
    assert_eq!(read(&ida.zip(&[boat, boat]).await.2), files(&[("boat.jpg", "boat")]));
}

#[tokio::test]
async fn only_what_this_person_may_open() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let upload = [("a/same.txt", "1"), ("b/same.txt", "2"), ("c/secret", "3")];
    let saved = ida.upload(&top, &upload).await;
    let [one, two, secret] = [0, 1, 2].map(|n| saved[n]["id"].as_str().unwrap());
    let mut leo = Browser::logged_in(&ida.raff(), &db, person(&db, "leo").await).await;
    allow(&db, "leo", one, 10).await;
    allow(&db, "leo", two, 10).await;
    let (_, headers, zip) = leo.zip(&[one, two, secret]).await;
    assert_eq!(headers["content-disposition"], "attachment; filename*=UTF-8''Files.zip");
    assert_eq!(read(&zip), files(&[("same.txt", "1"), ("same (2).txt", "2")]));
    assert_eq!(leo.zip(&[secret]).await.0, StatusCode::NOT_FOUND);
    assert_eq!(leo.zip(&[&top]).await.0, StatusCode::NOT_FOUND);
    assert_eq!(leo.zip(&["x"]).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(leo.send("POST", "/api/zip", json!({})).await.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

/// Better one file less, and a word about it, than no zip at all.
#[tokio::test]
async fn it_says_what_is_missing() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let folder = ida.add_folder(&top, "a").await;
    ida.upload(&top, &[("a/bad", "virus"), ("a/good", "good")]).await;
    let bad = "update contents set scan = 'infected' where bytes = 5";
    testing::run(&db, bad).await;
    let (_, _, zip) = ida.zip(&[&folder]).await;
    let wanted = [
        ("Not in this zip.txt", "a/bad: This file has a virus.\n"),
        ("a/", ""),
        ("a/good", "good"),
    ];
    assert_eq!(read(&zip), files(&wanted));
    ida.language = "de";
    let (_, _, zip) = ida.zip(&[&folder]).await;
    let german = read(&zip);
    assert!(german.iter().any(|(name, _)| name.starts_with("Nicht in dieser")), "{german:?}");
}
