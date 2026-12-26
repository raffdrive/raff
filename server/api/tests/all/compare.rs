//! What is there already is not uploaded again.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::{Browser, person};
use crate::bundles::form;
use crate::folders::{allow, ida};

impl Browser {
    /// Which of these are the same, and which names are taken by something else?
    async fn compare(&mut self, folder: &str, files: &Value) -> (Value, Value) {
        let path = format!("/api/folders/{folder}/compare");
        let (status, answer) = self.send("POST", &path, files.clone()).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let sorted = |list: &Value| {
            let mut all: Vec<_> = list.as_array().unwrap().iter().map(Value::as_i64).collect();
            all.sort_unstable();
            json!(all)
        };
        (sorted(&answer["same"]), sorted(&answer["taken"]))
    }
}

#[tokio::test]
async fn only_what_is_missing_comes_again() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let at = "2026-05-01T10:00:00.123Z";
    let paths = ["a", "Trip/b", "Trip/Day 1/caf\u{e9}", "Trip/Day 2"];
    let list = json!(paths.map(|path| json!({ "path": path, "changedAt": at })));
    let (status, _) = ida.bundle(&top, form(&list, &["1", "22", "333", "4444"])).await;
    assert_eq!(status, StatusCode::OK);

    let file = |path: &str, bytes: i64, at: Value| json!({ "path": path, "bytes": bytes, "changedAt": at });
    let asked = json!([
        file("a", 1, json!(at)),
        file("Trip/b", 3, json!(at)),                 // other bytes
        file("Trip/Day 1/cafe\u{301}", 3, json!(at)), // written as Apple does
        file("Trip/Day 1/new", 1, json!(at)),
        file("Nowhere/a", 1, json!(at)),
        file("Trip/Day 1", 1, json!(at)),   // a folder
        file("Trip/Day 2/a", 1, json!(at)), // below a file
        file("a", 1, json!("2026-05-01T10:00:00.124Z")),
        file("a", 1, Value::Null), // some devices do not know when
        file("../a", 1, json!(at)),
        file("a\u{0}", 1, json!(at)),
    ]);
    assert_eq!(ida.compare(&top, &asked).await, (json!([0, 2]), json!([1, 5, 7, 8])));
    assert_eq!(ida.compare(&top, &json!([])).await, (json!([]), json!([])));

    // The disk lost one, so it has to come again.
    testing::run(&db, "update contents set is_damaged = true where bytes = 1").await;
    assert_eq!(ida.compare(&top, &asked).await.0, json!([2]));

    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let path = format!("/api/folders/{top}/compare");
    assert_eq!(leo.send("POST", &path, asked.clone()).await.0, StatusCode::NOT_FOUND);
    allow(&db, "leo", &top, 10).await;
    assert_eq!(leo.compare(&top, &asked).await.0, json!([2]));
    let many = json!(vec![asked[0].clone(); 5001]);
    assert_eq!(ida.send("POST", &path, many).await.0, StatusCode::BAD_REQUEST);
}
