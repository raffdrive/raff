//! A zip looks like a folder, and can become one.

use std::io::{Cursor, Write};

use axkit::axum::body::Body;
use axkit::axum::http::{HeaderMap, StatusCode};
use raff_db::testing;
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::browser::{Browser, owner, person};
use crate::bundles::all_good;
use crate::folders::allow;
use crate::looking::{Lit, lit};
use crate::zips::{FORM, read};

/// A name with a "/" at its end is a folder.
pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in files {
        if name.ends_with('/') {
            zip.add_directory(*name, options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}

const TRIP: [(&str, &[u8]); 5] = [
    ("Trip/day 1/boat.txt", b"a boat"),
    ("Trip/day 1/deep/sea.txt", b"the sea"),
    ("Trip/empty/", b""),
    ("Trip/list.txt", b"bread"),
    ("Trip/page.html", b"<script>"),
];

impl Lit {
    async fn add(&mut self, name: &str, files: &[(&str, &[u8])]) -> String {
        self.ida.upload_bytes(&self.top.clone(), name, &zip(files)).await;
        self.item(name).await["id"].as_str().unwrap().to_owned()
    }

    async fn unpack(&mut self, id: &str) -> (StatusCode, Value) {
        self.ida.send("POST", &format!("/api/files/{id}/unpack"), json!({})).await
    }
}

impl Browser {
    /// Name and ID of every line.
    async fn lines(&mut self, path: &str, folder: &str) -> Vec<(String, String)> {
        let folder = folder.replace(' ', "%20");
        let (status, answer) = self.get(&format!("{path}/inside?folder={folder}")).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let items = answer["items"].as_array().unwrap().iter();
        items.map(|it| (text(&it["name"]), text(&it["id"]))).collect()
    }

    async fn out(&mut self, path: &str, entry: &str) -> (StatusCode, HeaderMap, String) {
        let path = format!("{path}/inside/files/{entry}/content");
        let (status, headers, bytes) = self.ask("GET", &path, &[], Body::empty()).await;
        (status, headers, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Everything in a folder, with the folders in it.
    async fn all_in(&mut self, id: &str, path: &str) -> Vec<String> {
        let (_, folder) = self.get(&format!("/api/folders/{id}")).await;
        let mut all = Vec::new();
        for item in folder["items"].as_array().unwrap() {
            let path = format!("{path}{}", item["name"].as_str().unwrap());
            if item["isFolder"] == true {
                all.push(format!("{path}/"));
                let id = item["id"].as_str().unwrap();
                all.extend(Box::pin(self.all_in(id, &format!("{path}/"))).await);
            } else {
                all.push(path);
            }
        }
        all
    }
}

fn line(name: &str, id: &str) -> (String, String) {
    (name.into(), id.into())
}

#[tokio::test]
async fn it_opens_like_a_folder() {
    let mut lit = lit().await;
    let trip = lit.add("trip.zip", &TRIP).await;
    let path = format!("/api/files/{trip}");
    let (_, top) = lit.ida.get(&format!("{path}/inside")).await;
    assert_eq!(top["zip"]["name"], "trip.zip");
    assert_eq!((top["way"].as_array().unwrap().len(), &top["mayUnpack"]), (1, &json!(true)));
    assert_eq!((&top["items"][0]["bytes"], &top["isWhole"]), (&json!(26), &json!(true)));
    assert_eq!(lit.ida.lines(&path, "").await, [line("Trip", "Trip/")]);
    let inside = [
        line("day 1", "Trip/day 1/"),
        line("empty", "Trip/empty/"),
        line("list.txt", "3"),
        line("page.html", "4"),
    ];
    assert_eq!(lit.ida.lines(&path, "Trip/").await, inside);
    let other = lit.ida.get(&format!("{path}/inside?folder=other")).await;
    assert_eq!(other.0, StatusCode::NOT_FOUND);
    let evil = lit.ida.get(&format!("{path}/inside?folder=%00")).await;
    assert_eq!(evil.0, StatusCode::NOT_FOUND);

    let (status, headers, text) = lit.ida.out(&path, "3").await;
    assert_eq!(
        (status, &*text, &headers["content-length"]),
        (StatusCode::OK, "bread", &"5".parse().unwrap())
    );
    assert_eq!(headers["content-disposition"], "attachment; filename*=UTF-8''list.txt");
    let known = [("if-none-match", headers["etag"].to_str().unwrap())];
    let again = format!("{path}/inside/files/3/content");
    let again = lit.ida.ask("GET", &again, &known, Body::empty()).await;
    assert_eq!(again.0, StatusCode::NOT_MODIFIED);
    // A page from a zip is no page of Raff.
    let (_, headers, _) = lit.ida.out(&path, "4").await;
    assert_eq!(headers["content-type"], "application/octet-stream");
    for wrong in ["99", "Trip", "-1"] {
        assert_eq!(lit.ida.out(&path, wrong).await.0, StatusCode::NOT_FOUND, "{wrong}");
    }

    let form = "item=Trip%2Fday%201%2F&item=3";
    let (_, headers, some) =
        lit.ida.ask("POST", &format!("{path}/inside/zip"), &FORM, Body::from(form)).await;
    assert_eq!(headers["content-disposition"], "attachment; filename*=UTF-8''Files.zip");
    let names: Vec<_> = read(&some).into_keys().collect();
    assert_eq!(names, ["day 1/boat.txt", "day 1/deep/sea.txt", "list.txt"]);
    // A folder without a name is none.
    let some = format!("{path}/inside/zip");
    let (_, _, some) = lit.ida.ask("POST", &some, &FORM, Body::from("item=..%2F&item=3")).await;
    assert_eq!(read(&some).into_keys().collect::<Vec<_>>(), ["list.txt"]);

    lit.ida.upload_bytes(&lit.top.clone(), "no.zip", b"PK\x03\x04 is not enough").await;
    let no = lit.item("no.zip").await["id"].as_str().unwrap().to_owned();
    let (status, _) = lit.ida.get(&format!("/api/files/{no}/inside")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(lit.unpack(&no).await.0, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn it_becomes_a_folder() {
    let mut lit = lit().await;
    let trip = lit.add("holiday.zip", &TRIP).await;
    let (status, done) = lit.unpack(&trip).await;
    assert_eq!((status, &done["files"], &done["failed"]), (StatusCode::OK, &json!(4), &json!(0)));
    // It has one folder with everything in it, so there is no other one around that.
    assert_eq!(done["name"], "Trip");
    let id = done["id"].as_str().unwrap().to_owned();
    let all = ["day 1/", "day 1/deep/", "day 1/deep/sea.txt", "day 1/boat.txt", "empty/"];
    let all = all.iter().chain(&["list.txt", "page.html"]);
    assert_eq!(lit.ida.all_in(&id, "").await, all.copied().collect::<Vec<_>>());
    let (_, again) = lit.unpack(&trip).await;
    assert_eq!(again["name"], "Trip (2)");

    // Big files are alone on the disk.
    let big = vec![7; 3_000_000];
    let both = lit.add("both.zip", &[("big", &big), ("small", b"1")]).await;
    let (_, done) = lit.unpack(&both).await;
    assert_eq!((&done["name"], &done["files"]), (&json!("both"), &json!(2)));
    let id = done["id"].as_str().unwrap().to_owned();
    let (_, folder) = lit.ida.get(&format!("/api/folders/{id}")).await;
    assert_eq!(folder["items"][0]["bytes"], 3_000_000);
    assert_eq!(lit.unused().await, 0);
    all_good(&lit.db).await;

    // Nothing in it is something too.
    let empty = lit.add("empty.zip", &[]).await;
    let (_, done) = lit.unpack(&empty).await;
    assert_eq!((&done["name"], &done["files"]), (&json!("empty"), &json!(0)));
}

#[tokio::test]
async fn one_bad_file_does_not_stop_the_others() {
    let mut lit = lit().await;
    let long = "x".repeat(300);
    let mut bytes =
        zip(&[("good", b"it is good"), ("bad", b"it is bad"), (&long, b"1"), ("a/b", b"last")]);
    let at = bytes.windows(9).position(|it| it == b"it is bad").unwrap();
    bytes[at] = b'I';
    lit.ida.upload_bytes(&lit.top.clone(), "some.zip", &bytes).await;
    let id = lit.item("some.zip").await["id"].as_str().unwrap().to_owned();
    let (status, done) = lit.unpack(&id).await;
    assert_eq!((status, &done["files"], &done["failed"]), (StatusCode::OK, &json!(2), &json!(2)));
    assert_eq!(done["problems"][0], json!({ "path": "bad", "why": "It is damaged." }));
    assert_eq!(done["problems"][1]["why"], "No file can have this name.");
    let folder = done["id"].as_str().unwrap().to_owned();
    assert_eq!(lit.ida.all_in(&folder, "").await, ["a/", "a/b", "good"]);
    all_good(&lit.db).await;
}

/// Different names in the zip, but one and the same after what leads out of it is gone.
#[tokio::test]
async fn the_same_name_again_and_again() {
    let mut lit = lit().await;
    let names: Vec<_> = (0..60).map(|n| format!("{}a.txt", "./".repeat(n))).collect();
    let files: Vec<_> = names.iter().map(|name| (&**name, &b"1"[..])).collect();
    let id = lit.add("same.zip", &files).await;
    let (status, done) = lit.unpack(&id).await;
    assert_eq!((status, &done["files"], &done["failed"]), (StatusCode::OK, &json!(50), &json!(10)));
    assert_eq!(done["problems"][0]["why"], "Too many files in the zip have this name.");
}

#[tokio::test]
async fn only_where_i_may_and_where_it_fits() {
    let mut lit = lit().await;
    let trip = lit.add("trip.zip", &TRIP).await;
    let ben = person(&lit.db, "ben").await;
    let mut ben_browser = Browser::logged_in(&lit.raff, &lit.db, ben).await;
    let path = format!("/api/files/{trip}");
    let status = ben_browser.get(&format!("{path}/inside")).await.0;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Whoever may change only the file cannot put anything next to it.
    allow(&lit.db, "ben", &trip, 20).await;
    let (_, inside) = ben_browser.get(&format!("{path}/inside")).await;
    assert_eq!(inside["mayUnpack"], false);
    let status = ben_browser.send("POST", &format!("{path}/unpack"), json!({})).await.0;
    assert_eq!(status, StatusCode::NOT_FOUND);

    testing::run(&lit.db, "update drives set limit_bytes = 5").await;
    assert_eq!(lit.unpack(&trip).await.0, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(lit.unused().await, 0);
}

#[tokio::test]
async fn a_public_link_opens_it_too() {
    let mut lit = lit().await;
    owner(&lit.raff).await; // a link needs the address of this Raff
    let trip = lit.add("trip.zip", &TRIP).await;
    let other = lit.add("other.zip", &TRIP).await;
    let link = lit.ida.must("PUT", &format!("/api/items/{trip}/link"), json!({})).await;
    let key = link["address"].as_str().unwrap().split_once("/s#").unwrap().1.to_owned();
    let mut stranger = Browser::new(&lit.raff);
    let opened = stranger.must("POST", "/api/links/open", json!({ "key": key })).await;
    let at = format!("/api/links/{}/files", opened["id"].as_str().unwrap());
    let path = format!("{at}/{trip}");
    let (_, inside) = stranger.get(&format!("{path}/inside?folder=Trip/")).await;
    assert_eq!((&inside["mayUnpack"], &inside["way"]), (&json!(false), &json!([])));
    assert_eq!(
        (&inside["zip"]["changedBy"], &inside["items"][2]["id"]),
        (&Value::Null, &json!("3"))
    );
    assert_eq!(stranger.out(&path, "3").await.2, "bread");
    let some = format!("{path}/inside/zip");
    let (_, _, bytes) = stranger.ask("POST", &some, &FORM, Body::from("item=3")).await;
    assert_eq!(read(&bytes)["list.txt"], "bread");
    let many = Body::from(format!("item={}/&", "x".repeat(200)).repeat(6000));
    let (status, _, _) = stranger.ask("POST", &some, &FORM, many).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Its numbers only mean something for the version that they saw.
    let version = lit.item("trip.zip").await["version"].as_str().unwrap().to_owned();
    let one = format!("{path}/inside/files/3/content?version={version}");
    assert_eq!(stranger.ask("GET", &one, &[], Body::empty()).await.0, StatusCode::OK);
    lit.ida.upload_bytes(&lit.top.clone(), "trip.zip", &zip(&[("a", b"1")])).await;
    assert_eq!(stranger.ask("GET", &one, &[], Body::empty()).await.0, StatusCode::NOT_FOUND);
    let hidden = stranger.get(&format!("{at}/{other}/inside")).await;
    assert_eq!(hidden.0, StatusCode::NOT_FOUND);
}
