//! All folders of an upload, the empty ones too.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::{Browser, person};
use crate::folders::{allow, ida};

impl Browser {
    async fn tree(&mut self, folder: &str, paths: &Value) -> (StatusCode, Value) {
        self.send("POST", &format!("/api/folders/{folder}/tree"), paths.clone()).await
    }
}

#[tokio::test]
async fn empty_folders_come_too() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    ida.upload(&top, &[("Trip/Day 1/boat.jpg", "a boat"), ("note", "a file")]).await;
    let deep = "a/".repeat(100) + "a";
    let paths = json!([
        "Trip",
        "Trip/Day 1",
        "Trip/Day 2/Evening", // and the one above it
        "Trip/Day 2",
        "Trip/cafe\u{301}",
        "Trip/caf\u{e9}", // the same
        "note/inside",
        "note",
        "Trip/../up",
        deep,
        "",
    ]);
    let (status, made) = ida.tree(&top, &paths).await;
    assert_eq!((status, &made["new"]), (StatusCode::OK, &json!(3)), "{made}");
    let failed = made["failed"].as_array().unwrap().iter().map(|it| it["at"].as_i64().unwrap());
    assert_eq!(failed.collect::<Vec<_>>(), [8, 10, 6, 7, 9]);
    assert_eq!(ida.names(&top).await, ["Trip", "note"]);
    let (_, all) = ida.get(&format!("/api/folders/{top}")).await;
    let trip = all["items"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(ida.names(&trip).await, ["caf\u{e9}", "Day 1", "Day 2"]);

    let changes = "select count(*) from changes";
    let before = testing::count(&db, changes).await;
    assert_eq!(ida.tree(&top, &paths).await.1["new"], 0, "all are there already");
    assert_eq!(testing::count(&db, changes).await, before);

    let many = json!(vec!["a"; 5001]);
    assert_eq!(ida.tree(&top, &many).await.0, StatusCode::BAD_REQUEST);
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    assert_eq!(leo.tree(&top, &json!(["x"])).await.0, StatusCode::NOT_FOUND);
    allow(&db, "leo", &top, 10).await;
    assert_eq!(leo.tree(&top, &json!(["x"])).await.0, StatusCode::FORBIDDEN);
}

/// Two windows upload the same folder at the same moment.
#[tokio::test(flavor = "multi_thread")]
async fn each_folder_is_there_once() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let paths = json!((0..300).map(|n| format!("{}/{}/{n}", n % 3, n % 7)).collect::<Vec<_>>());
    let windows = (0..4).map(|_| {
        let (mut ida, top, paths) = (ida.again(), top.clone(), paths.clone());
        tokio::spawn(async move { ida.tree(&top, &paths).await })
    });
    let mut new = 0;
    for window in windows.collect::<Vec<_>>() {
        let (status, made) = window.await.unwrap();
        assert_eq!((status, &made["failed"]), (StatusCode::OK, &json!([])), "{made}");
        new += made["new"].as_i64().unwrap();
    }
    assert_eq!(new, 3 + 21 + 300);
    let folders = "select count(*) from nodes where parent_id is not null";
    assert_eq!(testing::count(&db, folders).await, new);
}
