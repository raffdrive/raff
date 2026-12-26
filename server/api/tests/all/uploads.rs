//! Big files, in pieces, over bad connections.

use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::StatusCode;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use raff_db::testing;
use futures_util::{StreamExt, stream};
use serde_json::json;

use crate::browser::{Browser, disk, person};
use crate::bundles::all_good;
use crate::folders::ida;

const VERSION: (&str, &str) = ("tus-resumable", "1.0.0");
const KIND: (&str, &str) = ("content-type", "application/offset+octet-stream");

fn metadata(pairs: &[(&str, &str)]) -> String {
    let pairs =
        pairs.iter().map(|(name, value)| format!("{name} {}", BASE64_STANDARD.encode(value)));
    pairs.collect::<Vec<_>>().join(",")
}

/// Different bytes at every place.
fn some(bytes: usize) -> Bytes {
    (0..bytes).map(|n| (n * 7 + n / 251) as u8).collect()
}

impl Browser {
    /// Says what will come, and gets an address for it.
    pub async fn begin(&mut self, folder: &str, about: &[(&str, &str)], bytes: usize) -> String {
        let (bytes, about) = (bytes.to_string(), metadata(about));
        let headers = [VERSION, ("upload-length", &bytes), ("upload-metadata", &about)];
        let path = format!("/api/folders/{folder}/uploads");
        let (status, headers, body) = self.ask("POST", &path, &headers, Body::empty()).await;
        assert_eq!(status, StatusCode::CREATED, "{body:?}");
        headers["location"].to_str().unwrap().into()
    }

    /// Sends bytes from this place on. Says how many are here after it, and which file it became.
    pub async fn go_on(
        &mut self,
        upload: &str,
        from: usize,
        bytes: impl Into<Body>,
    ) -> Result<(usize, Option<String>), StatusCode> {
        let from = from.to_string();
        let headers = [VERSION, KIND, ("upload-offset", &from)];
        let (status, headers, _) = self.ask("PATCH", upload, &headers, bytes.into()).await;
        if status != StatusCode::NO_CONTENT {
            return Err(status);
        }
        let header = |name: &str| Some(headers.get(name)?.to_str().unwrap().to_owned());
        Ok((header("upload-offset").unwrap().parse().unwrap(), header("raff-file")))
    }

    /// How many bytes are here?
    pub async fn is_here(&mut self, upload: &str) -> Result<usize, StatusCode> {
        let (status, headers, body) = self.ask("HEAD", upload, &[VERSION], Body::empty()).await;
        assert!(body.is_empty());
        if status != StatusCode::OK {
            return Err(status);
        }
        assert_eq!(headers["cache-control"], "no-store");
        Ok(headers["upload-offset"].to_str().unwrap().parse().unwrap())
    }
}

#[tokio::test]
async fn in_pieces_over_a_bad_connection() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let film = some(1_000_000);
    let when = "2024-02-29T12:00:00Z";
    let about = [("path", "Trip/Day 1/film.mp4"), ("changedAt", when)];
    let upload = ida.begin(&top, &about, film.len()).await;
    assert_eq!(ida.is_here(&upload).await, Ok(0));
    assert_eq!(ida.names(&top).await, [""; 0], "it only is there when it is complete");

    assert_eq!(ida.go_on(&upload, 0, film.slice(..300_000)).await, Ok((300_000, None)));
    // The connection breaks. What came until then is not lost.
    let pieces = [Ok(film.slice(300_000..500_000)), Err(Error::from(ErrorKind::ConnectionReset))];
    let broken = Body::from_stream(stream::iter(pieces));
    assert_eq!(ida.go_on(&upload, 300_000, broken).await, Err(StatusCode::BAD_REQUEST));
    assert_eq!(ida.is_here(&upload).await, Ok(500_000));
    assert_eq!(ida.go_on(&upload, 300_000, film.slice(300_000..)).await, Err(StatusCode::CONFLICT));

    let (here, file) = ida.go_on(&upload, 500_000, film.slice(500_000..)).await.unwrap();
    let file = file.unwrap();
    assert_eq!(here, film.len());
    assert_eq!(ida.download(&file).await, film);
    // The answer got lost? Asking again tells the same.
    assert_eq!(ida.is_here(&upload).await, Ok(film.len()));
    assert_eq!(ida.go_on(&upload, film.len(), "").await, Ok((film.len(), Some(file.clone()))));
    assert_eq!(ida.get(&upload).await.1["file"], file);

    let (_, trip) = ida.get(&format!("/api/folders/{top}")).await;
    let (_, day) =
        ida.get(&format!("/api/folders/{}", trip["items"][0]["id"].as_str().unwrap())).await;
    let (_, day) =
        ida.get(&format!("/api/folders/{}", day["items"][0]["id"].as_str().unwrap())).await;
    assert_eq!(
        (&day["items"][0]["name"], &day["items"][0]["changedAt"]),
        (&json!("film.mp4"), &json!(when))
    );
    all_good(&db).await;
}

#[tokio::test]
async fn a_new_connection_takes_over() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let film = some(400_000);
    let upload = ida.begin(&top, &[("path", "film")], film.len()).await;
    // The phone is in another network now, and the server does not know it yet.
    let (all_sent, is_sent) = tokio::sync::oneshot::channel();
    let silence = stream::once(async {
        all_sent.send(()).unwrap();
        std::future::pending().await
    });
    let silent = stream::iter([Ok::<_, Error>(film.slice(..100_000))]).chain(silence);
    let old = tokio::spawn({
        let (mut ida, upload) = (ida.again(), upload.clone());
        async move { ida.go_on(&upload, 0, Body::from_stream(silent)).await }
    });
    is_sent.await.unwrap();
    let here = ida.is_here(&upload).await.unwrap();
    assert_eq!(here, 100_000);
    assert_eq!(old.await.unwrap(), Err(StatusCode::SERVICE_UNAVAILABLE));
    let (_, file) = ida.go_on(&upload, here, film.slice(here..)).await.unwrap();
    assert_eq!(ida.download(&file.unwrap()).await, film);
}

/// The page closed before it heard that the upload was finished. Later somebody sends it again.
#[tokio::test]
async fn a_finished_one_is_only_there_as_long_as_its_file() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let about = [("path", "Trip/film.mp4"), ("changedAt", "2024-02-29T12:00:00Z")];
    for what in ["deleted", "renamed", "replaced"] {
        let upload = ida.begin(&top, &about, 3).await;
        let file = ida.go_on(&upload, 0, some(3)).await.unwrap().1.unwrap();
        assert_eq!(ida.is_here(&upload).await, Ok(3));
        let item = format!("/api/items/{file}");
        match what {
            "deleted" => drop(ida.delete(&file).await),
            "renamed" => drop(ida.must("PATCH", &item, json!({ "name": "old.mp4" })).await),
            _ => drop(ida.upload(&top, &[("Trip/film.mp4", "another one")]).await),
        }
        assert_eq!(ida.is_here(&upload).await, Err(StatusCode::NOT_FOUND), "{what}");
    }

    // The number after its name does not make it another file.
    let both = [("path", "Trip/film.mp4"), ("ifExists", "keepBoth")];
    let upload = ida.begin(&top, &both, 4).await;
    ida.go_on(&upload, 0, some(4)).await.unwrap();
    assert_eq!(ida.is_here(&upload).await, Ok(4));
}

/// Many clients at once, all sure that they are the right one.
#[tokio::test(flavor = "multi_thread")]
async fn everybody_sends_the_same_upload() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let film = some(3_000_000);
    let upload = ida.begin(&top, &[("path", "film")], film.len()).await;
    let clients = (0..8).map(|n| {
        let (mut ida, upload, film) = (ida.again(), upload.clone(), film.clone());
        tokio::spawn(async move {
            loop {
                let here = match ida.is_here(&upload).await.unwrap() {
                    here if here == film.len() => return,
                    here => here,
                };
                let end = film.len().min(here + 100_000 + n * 9_999);
                let _ = ida.go_on(&upload, here, film.slice(here..end)).await;
            }
        })
    });
    for client in clients.collect::<Vec<_>>() {
        client.await.unwrap();
    }
    let file = ida.get(&upload).await.1["file"].as_str().unwrap().to_owned();
    assert_eq!(ida.download(&file).await, film);
    assert_eq!(ida.names(&top).await, ["film"]);
    all_good(&db).await;
}

#[tokio::test]
async fn it_is_saved_whatever_happened_to_its_name() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let mut uploads = Vec::new();
    for path in ["a", "b/c", "d"] {
        uploads.push(ida.begin(&top, &[("path", path)], 3).await);
    }
    ida.add_folder(&top, "a").await; // where the file should be
    ida.upload(&top, &[("b", "a file, not a folder"), ("d", "old")]).await;
    for (upload, bytes) in uploads.iter().zip(["one", "two", "new"]) {
        assert!(ida.go_on(upload, 0, bytes).await.unwrap().1.is_some());
    }
    assert_eq!(ida.names(&top).await, ["a", "a (2)", "b", "c", "d"]);
    assert_eq!(testing::count(&db, "select count(*) from versions").await, 5, "two of d");

    // The same bytes again need no space.
    let files = testing::count(&db, "select count(*) from stored_files").await;
    let again = ida.begin(&top, &[("path", "e"), ("ifExists", "keepBoth")], 3).await;
    assert!(ida.go_on(&again, 0, "one").await.unwrap().1.is_some());
    assert_eq!(testing::count(&db, "select count(*) from stored_files").await, files);
    all_good(&db).await;
}

#[tokio::test]
async fn small_things() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    // An empty file is there at once.
    let empty = ida.begin(&top, &[("path", "empty")], 0).await;
    assert_eq!(ida.names(&top).await, ["empty"]);
    assert!(ida.get(&empty).await.1["file"].is_string());
    // All bytes come with the first request.
    let (about, path) = (metadata(&[("path", "at once")]), format!("/api/folders/{top}/uploads"));
    let headers = [VERSION, KIND, ("upload-length", "5"), ("upload-metadata", &about)];
    let (_, headers, _) = ida.ask("POST", &path, &headers, "hello".into()).await;
    assert_eq!(headers["upload-offset"], "5");
    let file = headers["raff-file"].to_str().unwrap().to_owned();
    assert_eq!(ida.download(&file).await, "hello");

    // Cancelled: nothing stays.
    let upload = ida.begin(&top, &[("path", "never")], 10).await;
    ida.go_on(&upload, 0, "half").await.unwrap();
    let on_disk = "select path from stored_files where saved_at is null";
    let on_disk = testing::texts(&db, on_disk).await.remove(0);
    assert!(disk().read(&on_disk, 0, 1).await.is_ok());
    let cancel = ida.ask("DELETE", &upload, &[VERSION], Body::empty()).await.0;
    assert_eq!(cancel, StatusCode::NO_CONTENT);
    assert!(disk().read(&on_disk, 0, 1).await.is_err());
    assert_eq!(ida.is_here(&upload).await, Err(StatusCode::NOT_FOUND));
    all_good(&db).await;
}

#[tokio::test]
async fn what_is_not_possible() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let path = format!("/api/folders/{top}/uploads");
    let good = metadata(&[("path", "a")]);
    let bad_name = metadata(&[("path", "../a")]);
    let bad_time = metadata(&[("path", "a"), ("changedAt", "yesterday")]);
    for (version, length, about, expected) in [
        ("0.2.2", "5", good.as_str(), StatusCode::PRECONDITION_FAILED),
        ("1.0.0", "-5", &good, StatusCode::BAD_REQUEST),
        ("1.0.0", "x", &good, StatusCode::BAD_REQUEST),
        ("1.0.0", "5", "", StatusCode::BAD_REQUEST),
        ("1.0.0", "5", "path", StatusCode::BAD_REQUEST),
        ("1.0.0", "5", "path ?", StatusCode::BAD_REQUEST),
        ("1.0.0", "5", &bad_name, StatusCode::BAD_REQUEST),
        ("1.0.0", "5", &bad_time, StatusCode::BAD_REQUEST),
        ("1.0.0", "9000000000000000000", &good, StatusCode::INSUFFICIENT_STORAGE),
    ] {
        let headers =
            [("tus-resumable", version), ("upload-length", length), ("upload-metadata", about)];
        let (status, _, body) = ida.ask("POST", &path, &headers, Body::empty()).await;
        assert_eq!(status, expected, "{version} {length} {about} {body:?}");
    }

    let upload = ida.begin(&top, &[("path", "a")], 5).await;
    assert_eq!(ida.go_on(&upload, 0, "too many bytes").await, Err(StatusCode::BAD_REQUEST));
    assert_eq!(ida.go_on(&upload, 1, "x").await, Err(StatusCode::CONFLICT));
    let headers = [VERSION, ("content-type", "text/plain"), ("upload-offset", "0")];
    let (status, ..) = ida.ask("PATCH", &upload, &headers, "hello".into()).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    assert_eq!(leo.is_here(&upload).await, Err(StatusCode::NOT_FOUND));
    assert_eq!(leo.go_on(&upload, 0, "hello").await, Err(StatusCode::NOT_FOUND));

    // Two big ones that only fit one after the other.
    testing::run(&db, "update drives set limit_bytes = 100").await;
    ida.begin(&top, &[("path", "b")], 90).await;
    let about = metadata(&[("path", "c")]);
    let headers = [VERSION, ("upload-length", "20"), ("upload-metadata", &about)];
    let (status, ..) = ida.ask("POST", &path, &headers, Body::empty()).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_one_gets_the_last_room() {
    let (mut ida, db) = ida().await;
    let path = format!("/api/folders/{}/uploads", ida.top().await);
    testing::run(&db, "update drives set limit_bytes = 100").await;
    let all = (0..16).map(|n| {
        let (mut ida, path) = (ida.again(), path.clone());
        tokio::spawn(async move {
            let about = metadata(&[("path", &format!("film {n}"))]);
            let headers = [VERSION, ("upload-length", "60"), ("upload-metadata", &about)];
            ida.ask("POST", &path, &headers, Body::empty()).await.0
        })
    });
    let mut began = 0;
    for answer in all.collect::<Vec<_>>() {
        match answer.await.unwrap() {
            StatusCode::CREATED => began += 1,
            status => assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE),
        }
    }
    assert_eq!(began, 1);
}

#[tokio::test]
async fn skipped_is_not_saved() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    ida.upload(&top, &[("a", "old")]).await;
    let about = [("path", "a"), ("ifExists", "skip")];
    let upload = ida.begin(&top, &about, 3).await;
    assert_eq!(ida.go_on(&upload, 0, "new").await, Ok((3, None)));
    assert!(ida.get(&upload).await.1["file"].is_null());
    let upload = ida.begin(&top, &about, 3).await;
    assert!(ida.go_on(&upload, 0, "old").await.unwrap().1.is_some(), "it is there");
    testing::run(&db, "update drives set limit_bytes = 6").await;
    ida.begin(&top, &[("path", "b")], 3).await; // nothing that is skipped takes room
    all_good(&db).await;
}

#[tokio::test]
async fn the_connection_breaks_at_the_wrong_moment() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let broken = |bytes| {
        let pieces = [Ok(Bytes::from_static(bytes)), Err(Error::from(ErrorKind::ConnectionReset))];
        Body::from_stream(stream::iter(pieces))
    };
    // Before anybody knows its address: nobody could go on with it.
    let (about, path) = (metadata(&[("path", "film")]), format!("/api/folders/{top}/uploads"));
    let headers = [VERSION, KIND, ("upload-length", "5"), ("upload-metadata", &about)];
    let (status, ..) = ida.ask("POST", &path, &headers, broken(b"hel")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(testing::count(&db, "select count(*) from uploads").await, 0);
    assert_eq!(testing::count(&db, "select count(*) from stored_files").await, 0);
    // After the last byte: it is complete.
    let upload = ida.begin(&top, &[("path", "film")], 5).await;
    let (_, file) = ida.go_on(&upload, 0, broken(b"hello")).await.unwrap();
    assert_eq!(ida.download(&file.unwrap()).await, "hello");
}

/// If the disk does not delete it now, the cleaning has to know about it later.
#[tokio::test]
async fn a_cancelled_upload_is_only_forgotten_when_it_is_gone() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let upload = ida.begin(&top, &[("path", "film")], 10).await;
    ida.go_on(&upload, 0, "half").await.unwrap();
    let path = testing::texts(&db, "select path from stored_files").await.remove(0);
    let on_disk = Path::new(env!("CARGO_TARGET_TMPDIR")).join("files").join(&path);
    fs::remove_file(&on_disk).unwrap();
    fs::create_dir(&on_disk).unwrap(); // this cannot be deleted like a file
    assert_eq!(ida.send("DELETE", &upload, json!(null)).await.0, StatusCode::NO_CONTENT);
    assert_eq!(testing::texts(&db, "select path from stored_files").await, [path]);
    fs::remove_dir(on_disk).unwrap();
}

/// The database is from yesterday, and since then somebody cancelled the upload, or sent less again.
#[tokio::test]
async fn after_a_restore_the_bytes_can_be_missing() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let film = some(1000);
    for is_shorter in [false, true] {
        let upload = ida.begin(&top, &[("path", "film")], film.len()).await;
        ida.go_on(&upload, 0, film.slice(..600)).await.unwrap();
        let path =
            testing::texts(&db, "select path from stored_files where saved_at is null").await;
        disk().remove(&path[0]).await.unwrap();
        if is_shorter {
            disk().create(&path[0]).await.unwrap();
        }
        assert_eq!(ida.go_on(&upload, 600, film.slice(600..)).await, Err(StatusCode::CONFLICT));
        assert_eq!(ida.is_here(&upload).await, Ok(0), "so it begins again");
        let (_, file) = ida.go_on(&upload, 0, film.clone()).await.unwrap();
        assert_eq!(ida.download(&file.unwrap()).await, film);
        testing::run(&db, "delete from uploads").await;
    }
    all_good(&db).await;
}
