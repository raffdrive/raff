//! Deleting, and taking it back.

use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::browser::{Browser, person};
use crate::bundles::all_good;
use crate::folders::{allow, ida, names};

impl Browser {
    pub async fn delete(&mut self, item: &str) -> StatusCode {
        self.send("DELETE", &format!("/api/items/{item}"), Value::Null).await.0
    }

    async fn restore(&mut self, item: &str) -> Value {
        let (status, back) =
            self.send("POST", &format!("/api/items/{item}/restore"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{back}");
        back
    }

    async fn cannot_restore(&mut self, item: &str) -> StatusCode {
        self.send("POST", &format!("/api/items/{item}/restore"), Value::Null).await.0
    }

    pub async fn my_drive(&mut self) -> String {
        self.get("/api/drives").await.1[0]["id"].as_str().unwrap().into()
    }

    async fn trash(&mut self) -> Vec<String> {
        let path = format!("/api/drives/{}/trash", self.my_drive().await);
        let (status, trash) = self.get(&path).await;
        assert_eq!((status, &trash["days"]), (StatusCode::OK, &json!(30)));
        names(&trash["items"])
    }

    pub async fn versions(&mut self, file: &str) -> Vec<Value> {
        let (status, versions) = self.get(&format!("/api/files/{file}/versions")).await;
        assert_eq!(status, StatusCode::OK);
        versions.as_array().unwrap().clone()
    }
}

fn id(saved: &Value) -> String {
    saved["id"].as_str().unwrap().into()
}

#[tokio::test]
async fn into_the_trash_and_back() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("Trip/a", "1"), ("Trip/b", "2"), ("c", "3")]).await;
    let (a, c) = (id(&saved[0]), id(&saved[2]));
    let trip = id(&ida.get(&format!("/api/folders/{top}")).await.1["items"][0]);

    assert_eq!(ida.delete(&c).await, StatusCode::NO_CONTENT);
    assert_eq!(ida.delete(&c).await, StatusCode::NOT_FOUND, "it is there already");
    assert_eq!(ida.delete(&trip).await, StatusCode::NO_CONTENT);
    assert_eq!(ida.names(&top).await, [""; 0]);
    assert_eq!(ida.trash().await, ["Trip", "c"]);
    // Everything inside is gone with it.
    assert_eq!(ida.names(&trip).await, ["404"]);
    let (status, ..) = ida.ask("GET", &format!("/api/files/{a}/content"), &[], Body::empty()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(ida.cannot_restore(&a).await, StatusCode::NOT_FOUND, "only the folder was deleted");

    assert_eq!(ida.restore(&trip).await, json!({ "folder": top, "name": "Trip" }));
    assert_eq!(ida.names(&trip).await, ["a", "b"]);
    // Somebody took its name.
    ida.upload(&top, &[("c", "another one")]).await;
    assert_eq!(ida.restore(&c).await["name"], "c (2)");
    assert_eq!(ida.names(&top).await, ["Trip", "c", "c (2)"]);
    assert_eq!(ida.trash().await, [""; 0]);
    assert_eq!(ida.delete(&top).await, StatusCode::CONFLICT, "the top folder stays");
    all_good(&db).await;
}

#[tokio::test]
async fn its_folder_is_gone() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let file = id(&ida.upload(&top, &[("Trip/a", "1")]).await[0]);
    let trip = id(&ida.get(&format!("/api/folders/{top}")).await.1["items"][0]);
    ida.delete(&file).await;
    ida.delete(&trip).await;
    let (_, trash) = ida.get(&format!("/api/drives/{}/trash", ida.again().my_drive().await)).await;
    assert_eq!(
        (&trash["items"][1]["folder"], &trash["items"][1]["trashedBy"]),
        (&json!("Trip"), &json!("ida"))
    );
    assert_eq!(ida.restore(&file).await["folder"], top);
    assert_eq!(ida.names(&top).await, ["a"]);
}

#[tokio::test]
async fn who_may_do_what() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("Shared/a", "1"), ("b", "2")]).await;
    let (a, b) = (id(&saved[0]), id(&saved[1]));
    let shared = id(&ida.get(&format!("/api/folders/{top}")).await.1["items"][0]);
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;

    allow(&db, "leo", &shared, 10).await;
    assert_eq!(leo.delete(&a).await, StatusCode::FORBIDDEN);
    allow(&db, "leo", &shared, 20).await;
    assert_eq!(
        leo.delete(&shared).await,
        StatusCode::FORBIDDEN,
        "it is in a folder of somebody else"
    );
    assert_eq!(leo.delete(&a).await, StatusCode::NO_CONTENT);
    let trash = format!("/api/drives/{}/trash", ida.my_drive().await);
    assert_eq!(leo.get(&trash).await.0, StatusCode::NOT_FOUND);
    assert_eq!(leo.send("DELETE", &trash, Value::Null).await.0, StatusCode::NOT_FOUND);
    let forever = format!("/api/trash/{a}");
    assert_eq!(leo.send("DELETE", &forever, Value::Null).await.0, StatusCode::NOT_FOUND);
    // But whoever put it there can take it back.
    leo.restore(&a).await;
    ida.delete(&b).await;
    assert_eq!(leo.cannot_restore(&b).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn deleted_for_ever() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let files = [("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")];
    let saved = ida.upload(&top, &files).await;
    let ids: Vec<_> = saved.as_array().unwrap().iter().map(id).collect();
    for file in &ids {
        ida.delete(file).await;
    }
    let forever = format!("/api/trash/{}", ids[0]);
    assert_eq!(ida.send("DELETE", &forever, Value::Null).await.0, StatusCode::NO_CONTENT);
    assert_eq!(ida.trash().await, ["d", "c", "b"]);
    assert_eq!(ida.cannot_restore(&ids[0]).await, StatusCode::NOT_FOUND);

    testing::run(&db, "update nodes set trashed_at = now() - interval '31 days' where name = 'b'")
        .await;
    assert_eq!(ida.trash().await, ["d", "c"]);
    assert_eq!(ida.cannot_restore(&ids[1]).await, StatusCode::NOT_FOUND);

    let all = format!("/api/drives/{}/trash", ida.my_drive().await);
    let (_, part) = ida.get(&format!("{all}?most=1")).await;
    assert_eq!(names(&part["items"]), ["d"]);
    ida.restore(&ids[3]).await; // and the next part still begins in the same place
    let part = format!("{all}?most=1&after={}", part["next"].as_str().unwrap());
    let (_, part) = ida.get(&part).await;
    assert_eq!((names(&part["items"]), &part["next"]), (vec!["c".into()], &Value::Null));
    assert_eq!(ida.send("DELETE", &all, Value::Null).await.0, StatusCode::NO_CONTENT);
    assert_eq!(ida.trash().await, [""; 0]);
}

#[tokio::test]
async fn back_to_an_older_version() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let file = id(&ida.upload(&top, &[("a", "first")]).await[0]);
    for text in ["second one", "third"] {
        ida.upload(&top, &[("a", text)]).await;
    }
    let versions = ida.versions(&file).await;
    let shown: Vec<_> =
        versions.iter().map(|v| (v["bytes"].as_i64().unwrap(), v["isNewest"] == true)).collect();
    assert_eq!(shown, [(5, true), (10, false), (5, false)]);
    assert_eq!(versions[0]["createdBy"], "ida");

    let go_back = |version: &Value| {
        format!("/api/files/{file}/versions/{}/restore", version["id"].as_str().unwrap())
    };
    let (newest, second) = (go_back(&versions[0]), go_back(&versions[1]));
    assert_eq!(
        ida.send("POST", &newest, Value::Null).await.0,
        StatusCode::NOT_FOUND,
        "it is there"
    );
    assert_eq!(ida.send("POST", &second, Value::Null).await.0, StatusCode::NO_CONTENT);
    assert_eq!(ida.download(&file).await, "second one");
    assert_eq!(ida.versions(&file).await.len(), 4, "nothing is lost on the way back");
    all_good(&db).await;

    testing::run(&db, "update versions set replaced_at = now() - interval '31 days' where replaced_at is not null").await;
    assert_eq!(ida.versions(&file).await.len(), 1);
    let first = go_back(&versions[2]);
    assert_eq!(ida.send("POST", &first, Value::Null).await.0, StatusCode::NOT_FOUND);
    let old = format!("/api/files/{file}/content?version={}", id(&versions[2]));
    assert_eq!(ida.ask("GET", &old, &[], Body::empty()).await.0, StatusCode::NOT_FOUND);

    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    allow(&db, "leo", &file, 10).await;
    assert_eq!(leo.send("POST", &second, Value::Null).await.0, StatusCode::FORBIDDEN);
}

/// Somebody moves it to another drive right now. What changed has to be said there.
#[tokio::test]
async fn an_older_version_waits_for_its_drive() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let file = id(&ida.upload(&top, &[("a", "old")]).await[0]);
    ida.upload(&top, &[("a", "new")]).await;
    let old = format!("/api/files/{file}/versions/{}/restore", id(&ida.versions(&file).await[1]));
    let moving = testing::moving(&db, ida.my_drive().await.parse().unwrap()).await;
    let mut back = tokio::spawn(async move { ida.send("POST", &old, Value::Null).await.0 });
    assert!(timeout(Duration::from_millis(300), &mut back).await.is_err());
    drop(moving);
    assert_eq!(back.await.unwrap(), StatusCode::NO_CONTENT);
}
