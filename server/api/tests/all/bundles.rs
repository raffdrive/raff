//! Many small files in one request.

use std::io::{Error, ErrorKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::StatusCode;
use futures_util::{StreamExt, stream};
use raff_core::disk::Content;
use raff_db::{Db, testing};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task::yield_now;
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, disk, person};
use crate::folders::{allow, ida, names};

const FORM: (&str, &str) = ("content-type", "multipart/form-data; boundary=x");

/// What a browser sends for a form with files.
pub fn form(list: &Value, files: &[&str]) -> String {
    let mut form = format!("--x\r\nContent-Disposition: form-data; name=files\r\n\r\n{list}\r\n");
    for file in files {
        let head = "Content-Disposition: form-data; name=file; filename=blob";
        form += &format!("--x\r\n{head}\r\n\r\n{file}\r\n");
    }
    form + "--x--\r\n"
}

impl Browser {
    /// Uploads files: where each one goes, and what is in it.
    pub async fn upload(&mut self, folder: &str, files: &[(&str, &str)]) -> Value {
        self.upload_as("newVersion", folder, files).await
    }

    pub async fn upload_as(&mut self, how: &str, folder: &str, files: &[(&str, &str)]) -> Value {
        let list = files.iter().map(|(path, _)| json!({ "path": path, "ifExists": how }));
        let bytes: Vec<_> = files.iter().map(|(_, bytes)| *bytes).collect();
        let (status, saved) = self.bundle(folder, form(&list.collect(), &bytes)).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        saved
    }

    pub async fn bundle(&mut self, folder: &str, form: impl Into<Body>) -> (StatusCode, Value) {
        let path = format!("/api/folders/{folder}/files");
        let (status, _, body) = self.ask("POST", &path, &[FORM], form.into()).await;
        (status, serde_json::from_slice(&body).unwrap())
    }
}

/// Is everything that must be there really there, on the disk too?
pub async fn all_good(db: &Db) {
    assert_eq!(testing::mistakes(db).await, Vec::<String>::new());
    for (path, hash, bytes, position) in testing::contents(db).await {
        let (bytes, position) = (bytes as u64, position as u64);
        let content = Content { hash: hash.try_into().unwrap(), bytes, position };
        assert!(disk().is_intact(&path, &content).await.unwrap(), "{path} is damaged");
    }
}

fn problems(saved: &Value) -> Vec<&str> {
    let problem = |file: &Value| file["problem"].is_string();
    let files = saved.as_array().unwrap().iter().filter(|file| problem(file));
    files.map(|file| file["name"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn a_folder_with_everything_in_it() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let trip = [("Trip/Day 1/boat.jpg", "a boat"), ("Trip/plan.txt", ""), ("note.txt", "buy milk")];
    let saved = ida.upload(&top, &trip).await;
    assert_eq!(
        (names(&saved), problems(&saved)),
        (strings(["boat.jpg", "plan.txt", "note.txt"]), vec![])
    );
    assert_eq!(ida.names(&top).await, ["Trip", "note.txt"]);
    let (_, all) = ida.get(&format!("/api/folders/{top}")).await;
    let folder = all["items"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!((&all["items"][1]["bytes"], &all["items"][1]["id"]), (&json!(8), &saved[2]["id"]));
    assert_eq!(ida.names(&folder).await, ["Day 1", "plan.txt"]);
    assert_eq!(ida.get("/api/drives").await.1[0]["usedBytes"], 14);

    // The same again changes nothing at all, and needs no space.
    let before = counts(&db).await;
    assert_eq!(ida.upload(&top, &trip).await, saved);
    assert_eq!(counts(&db).await, before);
    all_good(&db).await;
}

async fn counts(db: &Db) -> [i64; 6] {
    let mut counts = [0; 6];
    for (count, sql) in counts.iter_mut().zip([
        "select count(*) from nodes",
        "select count(*) from versions",
        "select count(*) from contents",
        "select count(*) from stored_files",
        "select count(*) from changes",
        "select count(*) from actions",
    ]) {
        *count = testing::count(db, sql).await;
    }
    counts
}

fn strings<const N: usize>(texts: [&str; N]) -> Vec<String> {
    texts.map(String::from).into()
}

#[tokio::test]
async fn the_name_is_there_already() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let first = ida.upload(&top, &[("a.txt", "one"), ("b.txt", "one")]).await;

    let newer = ida.upload(&top, &[("a.txt", "two")]).await;
    assert_eq!(newer[0]["id"], first[0]["id"], "still the same file");
    assert_eq!(testing::count(&db, "select count(*) from versions").await, 3);
    let old = "select count(*) from versions where replaced_at is not null";
    assert_eq!(testing::count(&db, old).await, 1);

    let twice = [("a.txt", "x"), ("a.txt", "y"), ("new.txt", "z"), ("new.txt", "z")];
    let both = ida.upload_as("keepBoth", &top, &twice).await;
    assert_eq!(names(&both), ["a (2).txt", "a (3).txt", "new.txt", "new (2).txt"]);
    let again = ida.upload_as("keepBoth", &top, &twice[..2]).await;
    assert_eq!(again[1], both[1], "it comes again if the answer got lost, and is saved once");

    let skipped = ida.upload_as("skip", &top, &[("a.txt", "three"), ("c.txt", "three")]).await;
    assert_eq!((&skipped[0]["id"], problems(&skipped)), (&Value::Null, vec![]), "not saved");
    let same = ida.upload_as("skip", &top, &[("a.txt", "two")]).await;
    assert_eq!(same[0]["id"], first[0]["id"], "these bytes are there");
    assert_eq!(
        ida.names(&top).await,
        ["a (2).txt", "a (3).txt", "a.txt", "b.txt", "c.txt", "new (2).txt", "new.txt"]
    );
    assert_eq!(testing::count(&db, "select count(*) from contents where bytes = 5").await, 1);
    all_good(&db).await;
}

#[tokio::test]
async fn one_bad_file_does_not_stop_the_others() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    ida.add_folder(&top, "folder").await;
    ida.upload(&top, &[("file", "x")]).await;
    let deep = "a/".repeat(101) + "deep";
    let files = [
        ("good", "1"),
        ("../up", "2"),
        ("folder", "3"),
        ("file/inside", "4"),
        ("twice", "5"),
        ("twice", "6"),
        ("/top", "7"),
        (&deep, "8"),
        ("also good", "9"),
        ("", "10"),
    ];
    let saved = ida.upload(&top, &files).await;
    assert_eq!(
        problems(&saved),
        ["../up", "folder", "inside", "twice", "/top", "deep", ""],
        "{saved}"
    );
    assert_eq!(ida.names(&top).await, ["folder", "also good", "file", "good", "twice"]);
    let deepest = "a/".repeat(100) + "deep";
    let saved = ida.upload(&top, &[(&deepest, "8")]).await;
    let (deepest, name) = (saved[0]["id"].as_str().unwrap(), json!({ "name": "still open" }));
    assert_eq!(ida.change(deepest, name).await, StatusCode::NO_CONTENT);
    all_good(&db).await;
}

#[tokio::test]
async fn what_a_browser_would_never_send() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let one = json!([{ "path": "a" }]);
    let half = form(&one, &["some text"]).replace("--x--\r\n", "").replace("text\r\n", "te");
    for bad in [String::new(), "x".into(), form(&json!({}), &[]), form(&one, &[]), half] {
        let (status, answer) = ida.bundle(&top, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    }
    let many = vec![one[0].clone(); 1001];
    assert_eq!(ida.bundle(&top, form(&many.into(), &[])).await.0, StatusCode::BAD_REQUEST);
    let big = form(&one, &[&"x".repeat(33 * 1024 * 1024)]);
    assert_eq!(ida.bundle(&top, big).await.0, StatusCode::PAYLOAD_TOO_LARGE);

    // The connection breaks in the middle.
    let start = Bytes::from(form(&one, &["some te"]));
    let broken = [
        Ok(start.slice(..start.len() - 8)),
        Err(std::io::Error::from(std::io::ErrorKind::ConnectionReset)),
    ];
    let broken = Body::from_stream(futures_util::stream::iter(broken));
    assert_eq!(ida.bundle(&top, broken).await.0, StatusCode::BAD_REQUEST);

    assert_eq!(ida.names(&top).await, [""; 0]);
    assert_eq!(testing::count(&db, "select count(*) from stored_files").await, 0);
}

#[tokio::test]
async fn only_where_i_may_and_where_it_fits() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let one = || form(&json!([{ "path": "a" }]), &["some text"]);
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    assert_eq!(leo.bundle(&top, one()).await.0, StatusCode::NOT_FOUND);
    allow(&db, "leo", &top, 10).await;
    assert_eq!(leo.bundle(&top, one()).await.0, StatusCode::FORBIDDEN);
    allow(&db, "leo", &top, 20).await;
    assert_eq!(leo.bundle(&top, one()).await.0, StatusCode::OK);
    let file = ida.upload(&top, &[("b", "")]).await[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(ida.bundle(&file, one()).await.0, StatusCode::NOT_FOUND, "a file is no folder");

    testing::run(&db, "update drives set limit_bytes = 8").await;
    let (status, answer) = ida.bundle(&top, one()).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(answer["message"], "This drive is full.", "{answer}");
}

#[tokio::test]
async fn a_list_without_an_end_does_not_fill_the_memory() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let start = Bytes::from(form(&json!([]), &[]).replace("[]\r\n--x--\r\n", "[{"));
    let sent = Arc::new(AtomicUsize::new(0));
    let spaces = stream::unfold(sent.clone(), async |sent| {
        yield_now().await; // like a real connection, that never has everything at once
        sent.fetch_add(1000, Relaxed);
        Some((Bytes::from_static(&[b' '; 1000]), sent))
    });
    let endless = stream::once(async { start }).chain(spaces).map(Ok::<_, Error>);
    let (status, _) = ida.bundle(&top, Body::from_stream(endless)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(sent.load(Relaxed) < 1_500_000, "{sent:?}");
}

#[tokio::test]
async fn nobody_takes_all_the_places() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    allow(&db, "leo", &top, 20).await;
    let silent = (0..8).map(|_| {
        let (mut ida, top) = (ida.again(), top.clone());
        let silence = Body::from_stream(stream::pending::<Result<Bytes, Error>>());
        tokio::spawn(async move { ida.bundle(&top, silence).await })
    });
    let silent: Vec<_> = silent.collect();
    let one = || form(&json!([{ "path": "a" }]), &["some text"]);
    let short = Duration::from_millis(300);
    sleep(short).await; // all of them have a place now
    assert!(timeout(short, ida.bundle(&top, one())).await.is_err());
    assert_eq!(leo.bundle(&top, one()).await.0, StatusCode::OK);
    silent[0].abort();
    assert_eq!(ida.bundle(&top, one()).await.0, StatusCode::OK);
}

/// The server only notices that nobody waits for the answer any more.
#[tokio::test]
async fn a_broken_connection_leaves_nothing_on_the_disk() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let all = Bytes::from(form(&json!([{ "path": "a" }]), &["the first half"]));
    let half = all.slice(..all.len() - 20);
    let (breaks, is_broken) = oneshot::channel::<()>();
    let rest = stream::once(async {
        let _ = is_broken.await;
        Err(Error::from(ErrorKind::ConnectionReset))
    });
    let body = Body::from_stream(stream::iter([Ok(half)]).chain(rest));
    let on_disk = async |many: usize| loop {
        let paths = testing::texts(&db, "select path from stored_files").await;
        if paths.len() == many {
            return paths;
        }
        sleep(Duration::from_millis(5)).await;
    };
    let path = tokio::select! {
        answer = ida.bundle(&top, body) => panic!("{answer:?}"),
        path = on_disk(1) => path,
    };
    drop(breaks);
    timeout(Duration::from_secs(5), on_disk(0)).await.unwrap();
    assert!(disk().read(&path[0], 0, 1).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn many_at_the_same_time() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    // Everybody uploads the same names, half of the bytes are the same too, and somebody moves
    // folders around in between.
    let uploads = (0..12).map(|n| {
        let mut ida = ida.again();
        let top = top.clone();
        tokio::spawn(async move {
            for round in 0..4 {
                let files: Vec<_> = (0..30)
                    .map(|m| {
                        (format!("f{}/{}.txt", (m + n) % 3, m), format!("{}", m * (n % 2) + round))
                    })
                    .collect();
                let files: Vec<_> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                let how = if n % 3 == 0 { "keepBoth" } else { "newVersion" };
                let saved = ida.upload_as(how, &top, &files).await;
                assert_eq!(problems(&saved), [""; 0]);
            }
        })
    });
    let uploads: Vec<_> = uploads.collect();
    let away = ida.add_folder(&top, "away").await;
    for round in 0..10 {
        let (_, all) = ida.get(&format!("/api/folders/{top}")).await;
        let folders = all["items"].as_array().unwrap().iter();
        for folder in folders.filter(|item| item["name"].as_str().unwrap().starts_with('f')) {
            let new = json!({ "folder": away, "name": format!("{} {round}", folder["name"]) });
            assert_eq!(
                ida.change(folder["id"].as_str().unwrap(), new).await,
                StatusCode::NO_CONTENT
            );
        }
    }
    for upload in uploads {
        upload.await.unwrap();
    }
    all_good(&db).await;
}
