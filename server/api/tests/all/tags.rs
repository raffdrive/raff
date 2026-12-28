//! Tags: my own words on files, across folders.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::Browser;
use crate::folders::names;
use crate::sharing::three;

impl Browser {
    async fn tag(&mut self, name: &str) -> String {
        let new = self.must("POST", "/api/tags", json!({ "name": name })).await;
        new["id"].as_str().unwrap().to_owned()
    }

    async fn put_tag(&mut self, tag: &str, item: &str) -> StatusCode {
        self.send("PUT", &format!("/api/tags/{tag}/items/{item}"), Value::Null).await.0
    }
}

#[tokio::test]
async fn my_own_words_on_files() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let saved = ida.upload(&trip, &[("a", "a"), ("b", "b")]).await;
    let [a, b] = [0, 1].map(|n| saved[n]["id"].as_str().unwrap().to_owned());
    let (tax, bills) = (ida.tag("Tax 10").await, ida.tag("Tax 9").await);
    assert_eq!(ida.tag(" tax 10 ").await, tax, "the same one");
    for item in [&a, &trip, &a] {
        assert_eq!(ida.put_tag(&tax, item).await, StatusCode::NO_CONTENT);
    }
    ida.put_tag(&bills, &a).await;

    let (_, all) = ida.get("/api/tags").await;
    assert_eq!(names(&all), ["Tax 9", "Tax 10"]);
    assert_eq!((&all[0]["count"], &all[1]["count"]), (&json!(1), &json!(2)));
    let path = format!("/api/tags/{tax}/items");
    let (_, tagged) = ida.get(&path).await;
    assert_eq!(names(&tagged), ["Trip", "a"], "the last one first");
    assert_eq!(tagged[1]["tags"], json!([bills, tax]));
    let (_, folder) = ida.get(&format!("/api/folders/{trip}")).await;
    assert_eq!(folder["items"][0]["tags"], json!([bills, tax]));
    assert_eq!(folder["items"][1]["tags"], json!([]));

    // Nobody else sees them, uses them or changes them.
    let leo_id = testing::id_of(&db, "leo").await.to_string();
    ida.give(&trip, "person", &leo_id, "manage").await;
    let (_, folder) = leo.get(&format!("/api/folders/{trip}")).await;
    assert_eq!(folder["items"][0]["tags"], json!([]));
    assert_eq!(leo.get("/api/tags").await.1, json!([]));
    assert_eq!(leo.get(&path).await.1, json!([]));
    assert_eq!(leo.put_tag(&tax, &b).await, StatusCode::NOT_FOUND);
    let name = json!({ "name": "mine" });
    let one = format!("/api/tags/{tax}");
    assert_eq!(leo.send("PATCH", &one, name).await.0, StatusCode::NOT_FOUND);
    leo.must("DELETE", &one, Value::Null).await;
    assert_eq!(leo.tag("Tax 10").await.len(), 36, "but the same word");

    // What I may not open any more is not in my list, and nobody can tag it.
    let mine = leo.tag("Mine").await;
    assert_eq!(leo.put_tag(&mine, &b).await, StatusCode::NO_CONTENT);
    let (_, access) = ida.get(&format!("/api/items/{trip}/access")).await;
    let leos =
        access.as_array().unwrap().iter().find(|it| it["name"] == "leo").unwrap()["id"].clone();
    ida.must(
        "DELETE",
        &format!("/api/items/{trip}/access/{}", leos.as_str().unwrap()),
        Value::Null,
    )
    .await;
    assert_eq!(leo.get(&format!("/api/tags/{mine}/items")).await.1, json!([]));
    assert_eq!(leo.put_tag(&mine, &a).await, StatusCode::NOT_FOUND);

    let taken = json!({ "name": "TAX 9" });
    assert_eq!(ida.send("PATCH", &one, taken).await.0, StatusCode::CONFLICT);
    ida.must("PATCH", &one, json!({ "name": "Taxes" })).await;
    ida.must("DELETE", &format!("/api/tags/{bills}/items/{a}"), Value::Null).await;
    ida.delete(&trip).await;
    let (_, all) = ida.get("/api/tags").await;
    assert_eq!((names(&all), &all[1]["count"]), (vec!["Tax 9".into(), "Taxes".into()], &json!(1)));
    assert_eq!(ida.get(&path).await.1, json!([]), "all of it is in the trash");
    ida.must("DELETE", &one, Value::Null).await;
    assert_eq!(names(&ida.get("/api/tags").await.1), ["Tax 9"]);
}

#[tokio::test]
async fn not_every_word_is_a_tag() {
    let (_, mut ida, _, db, _) = three().await;
    let long = "x".repeat(51);
    for name in ["", "  ", "a\nb", long.as_str()] {
        let (status, _) = ida.send("POST", "/api/tags", json!({ "name": name })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
    }
    let many = "insert into tags (person_id, name)
      select p.id, n::text from people p, generate_series(1, 200) n where p.name = 'ida'";
    testing::run(&db, many).await;
    let (status, _) = ida.send("POST", "/api/tags", json!({ "name": "one more" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(ida.tag("7").await.len(), 36, "that one is there");
}
