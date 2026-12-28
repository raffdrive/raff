//! What happened to a file or folder, and who may know about it.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::Browser;
use crate::sharing::three;

impl Browser {
    /// Every line in a few words, the newest first.
    async fn activity(&mut self, item: &str) -> Vec<String> {
        let (status, answer) = self.get(&format!("/api/items/{item}/activity")).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["done"].as_array().unwrap().iter().map(in_words).collect()
    }
}

fn in_words(done: &Value) -> String {
    let names = done["items"].as_array().unwrap().iter().map(|item| {
        let is_gone = item["isHere"] == false;
        format!("{}{}", item["name"].as_str().unwrap(), if is_gone { " (gone)" } else { "" })
    });
    let mut words = vec![
        done["person"].as_str().unwrap_or("-").to_owned(),
        done["did"].as_str().unwrap().to_owned(),
        names.collect::<Vec<_>>().join("+"),
    ];
    let folder = |key: &str| done[key]["name"].as_str();
    for (word, text) in [
        ("from", done["oldName"].as_str().or(folder("from"))),
        ("to", done["newName"].as_str().or(folder("to")).or(done["whom"].as_str())),
        ("as", done["level"].as_str()),
    ] {
        words.extend(text.map(|text| format!("{word} {text:?}")));
    }
    words.join(" ")
}

#[tokio::test]
async fn what_happened_here() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let other = ida.add_folder(&top, "Other").await;
    let saved = ida.upload(&trip, &[("a", "a"), ("b", "b"), ("Day 1/c", "c")]).await;
    let [a, b] = [0, 1].map(|n| saved[n]["id"].as_str().unwrap().to_owned());
    ida.upload(&trip, &[("a", "newer")]).await;
    ida.change(&a, json!({ "name": "plan" })).await;
    ida.change(&b, json!({ "folder": other })).await;
    let copy = ida.copy(&a, &trip).await.unwrap();
    let copy = copy.0;
    ida.delete(&copy).await;
    let leo_id = testing::id_of(&db, "leo").await;
    ida.give(&trip, "person", &leo_id.to_string(), "view").await;
    ida.must("PUT", &format!("/api/items/{trip}/link"), json!({})).await;

    let shared = ["ida linkMade Trip", r#"ida accessGiven Trip to "leo" as "view""#];
    let changed = [
        "ida trashed plan (2) (gone)",
        "ida copied plan (2) (gone)",
        r#"ida moved b (gone) from "Trip" to "Other""#,
        r#"ida renamed plan from "a" to "plan""#,
        "ida fileSaved plan",
        "ida fileAdded b (gone)+plan",
        "ida folderAdded Day 1+Trip",
    ];
    assert_eq!(ida.activity(&trip).await, [&shared[..], &changed].concat());
    let all = ["ida moved b from \"Trip\" to \"Other\"", "ida folderAdded Other"];
    assert_eq!(ida.activity(&other).await, all);
    assert_eq!(
        ida.activity(&b).await,
        ["ida moved b from \"Trip\" to \"Other\"", "ida fileAdded b"]
    );

    // Leo may look, and only sees what is there, and no name from before.
    ida.change(&a, json!({ "name": "secret" })).await;
    ida.change(&a, json!({ "name": "plan" })).await;
    let seen = [
        r#"ida renamed plan to "plan""#,
        r#"ida renamed plan from "plan""#,
        r#"ida renamed plan to "plan""#,
        "ida fileSaved plan",
        "ida fileAdded plan",
        "ida folderAdded Day 1+Trip",
    ];
    assert_eq!(leo.activity(&trip).await, seen);
    ida.give(&b, "person", &leo_id.to_string(), "edit").await;
    let seen =
        [r#"leo renamed b2 from "b" to "b2""#, r#"ida moved b2 from "Trip""#, "ida fileAdded b2"];
    leo.change(&b, json!({ "name": "b2" })).await;
    assert_eq!(leo.activity(&b).await, seen, "not the folders that are closed for Leo");
    let path = format!("/api/items/{other}/activity");
    assert_eq!(leo.get(&path).await.0, StatusCode::NOT_FOUND);

    // For ever is for ever, but it is written down.
    ida.must("DELETE", &format!("/api/trash/{copy}"), Value::Null).await;
    let deleted = ida.activity(&trip).await;
    assert_eq!(deleted[0], "ida deleted plan (2) (gone)");
}

#[tokio::test]
async fn many_things_at_once_are_one_line() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let files: Vec<_> = (0..30).map(|n| format!("{n:02}")).collect();
    for some in files.chunks(10) {
        let some: Vec<_> = some.iter().map(|name| (name.as_str(), name.as_str())).collect();
        ida.upload(&top, &some).await;
    }
    let path = format!("/api/items/{top}/activity");
    let (_, all) = ida.get(&path).await;
    let first = &all["done"][0];
    let numbers = [&first["count"], &first["times"], &all["next"]];
    assert_eq!(numbers, [&json!(30), &json!(30), &Value::Null]);
    assert_eq!(first["items"].as_array().unwrap().len(), 5);

    // Part by part, nothing is missing and nothing comes twice.
    let (mut count, mut next) = (0, String::new());
    for _ in 0..5 {
        let (_, part) = ida.get(&format!("{path}?most=7{next}")).await;
        count += part["done"][0]["count"].as_i64().unwrap();
        let Some(after) = part["next"].as_str() else { break };
        next = format!("&after={after}");
    }
    assert_eq!(count, 30);

    // An hour later it is something else.
    let hour = "update actions set at = at - interval '1 hour' where detail ->> 'name' < '10'";
    testing::run(&db, hour).await;
    let counts: Vec<_> = ida.get(&path).await.1["done"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| it["count"].clone())
        .collect();
    assert_eq!(counts, [json!(20), json!(10)]);
}

#[tokio::test]
async fn how_often_a_link_was_opened() {
    let (_, mut ida, _, _, raff) = three().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let path = format!("/api/items/{trip}/link");
    let link = ida.must("PUT", &path, json!({})).await;
    assert_eq!((&link["opened"], &link["lastOpenedAt"]), (&json!(0), &Value::Null));
    let key = link["address"].as_str().unwrap().split_once('#').unwrap().1.to_owned();
    for _ in 0..3 {
        let mut stranger = Browser::new(&raff);
        for _ in 0..2 {
            stranger.must("POST", "/api/links/open", json!({ "key": key })).await;
        }
    }
    // Another rule changes nothing about it, another link does.
    let link = ida.must("PUT", &path, json!({ "password": "secret" })).await;
    assert_eq!((&link["opened"], link["lastOpenedAt"].is_string()), (&json!(3), true));
    assert_eq!(ida.activity(&trip).await[..2], ["ida linkChanged Trip", "- linkOpened Trip"]);
    assert_eq!(ida.get("/api/links").await.1[0]["link"]["opened"], 3);
    ida.must("DELETE", &path, Value::Null).await;
    assert_eq!(ida.must("PUT", &path, json!({})).await["opened"], 0);
}
