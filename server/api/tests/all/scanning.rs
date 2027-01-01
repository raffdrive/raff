//! Virus scanning with a scanner that is slow, and sometimes not there.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use raff_api::env::Sso;
use raff_api::scanning::Scanning;
use raff_core::scanner::Scanner;
use raff_db::{Db, testing};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, disk, person, start_with};
use crate::folders::allow;

/// Says the same words as ClamAV, but only knows the virus "virus".
struct Fake {
    address: String,
    is_there: Arc<AtomicBool>,
}

async fn fake() -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let is_there = Arc::new(AtomicBool::new(true));
    let here = is_there.clone();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            if here.load(Relaxed) {
                tokio::spawn(answer(stream));
            }
        }
    });
    Fake { address, is_there }
}

async fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut command = Vec::new();
    while command.last() != Some(&0) {
        command.push(stream.read_u8().await?);
    }
    if command == b"zPING\0" {
        return stream.write_all(b"PONG\0").await;
    }
    let mut file = Vec::new();
    loop {
        let length = stream.read_u32().await?;
        if length == 0 {
            break;
        }
        let mut piece = vec![0; length as usize];
        stream.read_exact(&mut piece).await?;
        file.extend(piece);
        if file.len() > 1_000_000 {
            return stream.write_all(b"INSTREAM size limit exceeded. ERROR\0").await;
        }
    }
    sleep(Duration::from_millis(100)).await;
    let file = String::from_utf8(file).unwrap();
    let answer: &[u8] = match &*file {
        "crash" => return Ok(()), // hangs up without a word
        "error" => b"stream: Can't allocate memory ERROR\0",
        "locked" => b"stream: Heuristics.Encrypted.Zip FOUND\0",
        file if file.contains("virus") => b"stream: Test-Virus FOUND\0",
        _ => b"stream: OK\0",
    };
    stream.write_all(answer).await
}

/// Ida shares a folder with Leo.
async fn both(scanning: &Scanning) -> (Browser, Browser, String, Db) {
    let db = testing::ready().await;
    let raff = start_with(&db, &Sso::default(), scanning.clone()).await;
    let (ida, leo) = (person(&db, "ida").await, person(&db, "leo").await);
    let mut ida = Browser::logged_in(&raff, &db, ida).await;
    let leo = Browser::logged_in(&raff, &db, leo).await;
    let top = ida.top().await;
    allow(&db, "leo", &top, 20).await;
    (ida, leo, top, db)
}

impl Browser {
    async fn open(&mut self, file: &str) -> StatusCode {
        self.ask("GET", &format!("/api/files/{file}/content"), &[], Body::empty()).await.0
    }
}

async fn scanned(db: &Db) {
    let wait = async {
        while testing::count(db, "select count(*) from contents where scan is null").await > 0 {
            sleep(Duration::from_millis(20)).await;
        }
    };
    assert!(timeout(Duration::from_secs(20), wait).await.is_ok(), "not everything is scanned");
}

#[tokio::test]
async fn others_wait_for_the_scan_and_nobody_gets_a_virus() {
    let fake = fake().await;
    let scanning = Scanning::with(Some(Scanner(fake.address)));
    let (mut ida, mut leo, top, db) = both(&scanning).await;
    let big = "x".repeat(1_500_000);
    let files = [
        ("good", "good"),
        ("bad", "a virus"),
        ("locked", "locked"),
        ("big", &big),
        ("crash", "crash"),
        ("error", "error"),
    ];
    let saved = ida.upload(&top, &files).await;
    let ids: Vec<_> = saved.as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
    for file in &ids {
        assert_eq!(ida.open(file).await, StatusCode::OK, "my own files open at once");
        assert_eq!(leo.open(file).await, StatusCode::FORBIDDEN);
    }
    // Nobody tells a visitor when the scan is done. So they hear that there is one, and look again.
    raff_db::settings::set(&db, "address", "https://files.example.com").await.unwrap();
    let link = ida.must("PUT", &format!("/api/items/{}/link", ids[0]), json!({})).await;
    let key = link["address"].as_str().unwrap().split_once('#').unwrap().1;
    let mut visitor = Browser::new(&ida.raff());
    let (_, opened) = visitor.send("POST", "/api/links/open", json!({ "key": key })).await;
    assert_eq!(opened["scansFiles"], true);

    let scanner = tokio::spawn(scanning.clone().run(db.clone(), disk()));
    scanned(&db).await;
    let mut open = Vec::new();
    for file in &ids {
        open.push((ida.open(file).await.is_success(), leo.open(file).await.is_success()));
    }
    // What the scanner cannot look into opens with a warning.
    let yes = (true, true);
    assert_eq!(open, [yes, (false, false), yes, yes, yes, yes]);
    let (_, folder) = leo.get(&format!("/api/folders/{top}")).await;
    let scans: Vec<_> = folder["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["scan"].as_str().unwrap())
        .collect();
    assert_eq!(
        scans,
        ["infected", "not_scannable", "not_scannable", "not_scannable", "clean", "not_scannable"]
    );
    let found = "select count(*) from actions where action = 'virus_found'";
    assert_eq!(testing::count(&db, found).await, 1);
    let (_, news) = ida.bell().await;
    assert_eq!((news.len(), news[0]["kind"].as_str()), (1, Some("virus")));

    // What was uploaded by Leo is Leo's own, even in a drive of Ida. And she does not know what he
    // put into it.
    scanner.abort();
    let file = leo.upload(&top, &[("from leo", "a virus?")]).await;
    let file = file[0]["id"].as_str().unwrap();
    let opens = (leo.open(file).await, ida.open(file).await);
    assert_eq!(opens, (StatusCode::OK, StatusCode::FORBIDDEN));
    // It does not become hers by going back to this version.
    ida.upload(&top, &[("from leo", "a newer one")]).await;
    let (_, versions) = ida.get(&format!("/api/files/{file}/versions")).await;
    let back = versions[1]["id"].as_str().unwrap();
    let back = format!("/api/files/{file}/versions/{back}/restore");
    assert_eq!(ida.send("POST", &back, Value::Null).await.0, StatusCode::FORBIDDEN);
    // And not by copying it.
    let unknown = leo.upload(&top, &[("also from leo", "another virus?")]).await;
    let unknown = unknown[0]["id"].as_str().unwrap();
    let (copy, _) = ida.copy(unknown, &top).await.unwrap();
    assert_eq!(ida.open(&copy).await, StatusCode::FORBIDDEN);
    let good = ids[0];
    let (copy, _) = ida.copy(good, &top).await.unwrap();
    assert_eq!(ida.open(&copy).await, StatusCode::OK);
}

#[tokio::test]
async fn without_a_scanner_everything_else_goes_on() {
    let fake = fake().await;
    fake.is_there.store(false, Relaxed);
    let scanning = Scanning::with(Some(Scanner(fake.address.clone())));
    let (mut ida, mut leo, top, db) = both(&scanning).await;
    let scanner = tokio::spawn(scanning.clone().run(db.clone(), disk()));
    let saved = ida.upload(&top, &[("a", "good")]).await;
    let file = saved[0]["id"].as_str().unwrap();
    sleep(Duration::from_millis(300)).await;
    assert_eq!(
        (ida.open(file).await, leo.open(file).await),
        (StatusCode::OK, StatusCode::FORBIDDEN)
    );
    fake.is_there.store(true, Relaxed);
    scanned(&db).await;
    assert_eq!(leo.open(file).await, StatusCode::OK);
    scanner.abort();

    // Switched off: nobody waits for something that never comes.
    let raff = start_with(&db, &Sso::default(), Scanning::with(None)).await;
    let saved = ida.upload(&top, &[("b", "new")]).await;
    let leo = testing::id_of(&db, "leo").await;
    let mut leo = Browser::logged_in(&raff, &db, leo).await;
    assert_eq!(leo.open(saved[0]["id"].as_str().unwrap()).await, StatusCode::OK);
}

/// The scanner was switched on just now, and the drive is full of files that it never saw.
#[tokio::test]
async fn new_files_do_not_wait_for_all_the_old_ones() {
    let scanning = Scanning::with(Some(Scanner(fake().await.address)));
    let (mut ida, mut leo, top, db) = both(&scanning).await;
    let old: Vec<_> = (0..100).map(|n| n.to_string()).collect();
    let old: Vec<_> = old.iter().map(|n| (n.as_str(), n.as_str())).collect();
    ida.upload(&top, &old).await;
    let scanner = tokio::spawn(scanning.clone().run(db.clone(), disk()));
    let waiting = "select count(*) from contents where scan is null";
    while testing::count(&db, waiting).await == 100 {
        sleep(Duration::from_millis(5)).await;
    }
    let new = ida.upload(&top, &[("new", "new")]).await;
    let new = new[0]["id"].as_str().unwrap();
    while leo.open(new).await != StatusCode::OK {
        sleep(Duration::from_millis(20)).await;
    }
    assert!(testing::count(&db, waiting).await > 50);
    scanner.abort();
}

/// That says nothing about a virus. As soon as it is there again, it is scanned.
#[tokio::test]
async fn the_disk_lost_a_file_before_the_scan() {
    let scanning = Scanning::with(Some(Scanner(fake().await.address)));
    let (mut ida, mut leo, top, db) = both(&scanning).await;
    let saved = ida.upload(&top, &[("a", "good")]).await;
    let path = testing::texts(&db, "select path from stored_files").await.remove(0);
    disk().remove(&path).await.unwrap();
    let scanner = tokio::spawn(scanning.clone().run(db.clone(), disk()));
    let damaged = "select count(*) from contents where is_damaged and scan is null";
    while testing::count(&db, damaged).await == 0 {
        sleep(Duration::from_millis(20)).await;
    }
    ida.upload(&top, &[("a", "good")]).await;
    scanned(&db).await;
    assert_eq!(leo.open(saved[0]["id"].as_str().unwrap()).await, StatusCode::OK);
    scanner.abort();
}
