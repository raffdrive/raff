//! What a search can be narrowed down to: menus with numbers, and typed words that could be a filter.

use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::Browser;
use crate::folders::ida;
use crate::looking::lit;
use crate::sharing::three;

impl Browser {
    async fn narrow(&mut self, filters: &str) -> Value {
        let (status, all) = self.get(&format!("/api/search/filters?{filters}")).await;
        assert_eq!(status, StatusCode::OK, "{all}");
        all
    }

    /// "Letter pdf": [("PDFs", "Letter", 2)]
    async fn offers(&mut self, text: &str) -> Vec<(String, String, u64)> {
        let path = format!("/api/search/offers?text={}", text.replace(' ', "+"));
        let (status, all) = self.get(&path).await;
        assert_eq!(status, StatusCode::OK, "{all}");
        let text = |it: &Value| it.as_str().unwrap().to_owned();
        let one = |it: &Value| {
            let labels = it["filters"].as_array().unwrap().iter().map(|it| text(&it["label"]));
            let labels: Vec<_> = labels.collect();
            (labels.join(" + "), text(&it["text"]), it["count"].as_u64().unwrap())
        };
        all.as_array().unwrap().iter().map(one).collect()
    }
}

/// The choices of a menu: `[("PDFs", 2)]`. Empty if it is not there.
fn menu(all: &Value, filter: &str) -> Vec<(String, u64)> {
    let menu = all["menus"].as_array().unwrap().iter().find(|menu| menu["filter"] == filter);
    let choices = menu.map(|menu| menu["choices"].as_array().unwrap().clone()).unwrap_or_default();
    let one =
        |it: &Value| (it["label"].as_str().unwrap().to_owned(), it["count"].as_u64().unwrap());
    choices.iter().map(one).collect()
}

fn some(all: &[(&str, u64)]) -> Vec<(String, u64)> {
    all.iter().map(|(label, count)| ((*label).to_owned(), *count)).collect()
}

#[tokio::test]
async fn every_choice_says_how_much_it_finds() {
    let mut lit = lit().await;
    let files = [
        ("Trip/boat.pdf", "\0"),
        ("Trip/boat plan.pdf", "\0\0"),
        ("boat.jpg", "\u{1}"),
        ("words.txt", "We took the boat."),
        ("other.txt", "Nothing."),
    ];
    let saved = lit.ida.upload(&lit.top, &files).await;
    lit.looked().await;
    let old = "update nodes set changed_at = '2025-03-14' where name = 'boat.jpg'";
    testing::run(&lit.db, old).await;
    let ida = &mut lit.ida;

    let all = ida.narrow("text=boat").await;
    assert_eq!(
        (&all["count"], &all["isMore"], &all["active"]),
        (&json!(4), &json!(false), &json!([]))
    );
    assert_eq!(menu(&all, "type"), some(&[("PDFs", 2), ("Pictures", 1), ("Texts", 1)]));
    let dates = menu(&all, "date");
    assert_eq!(dates[0], ("Today".into(), 3), "nothing is from yesterday, so nobody offers it");
    // All are by Ida, in her own drive, without a tag: there is nothing to choose.
    for filter in ["by", "from", "in", "tag", "starred", "size", "opened"] {
        assert_eq!(menu(&all, filter), [], "{filter}");
    }

    // The menu of a filter that is on still shows what else there would be.
    let pdf = ida.narrow("text=boat&type=pdf").await;
    assert_eq!(
        pdf["active"][0],
        json!({ "filter": "type", "value": "pdf", "label": "PDFs", "without": 4 })
    );
    assert_eq!(menu(&pdf, "type").len(), 3);
    assert_eq!(pdf["count"], 2);
    let trip = testing::ids(&lit.db, "select id from nodes where name = 'Trip'").await[0];
    let ida = &mut lit.ida;
    let none = ida.narrow(&format!("text=boat&in={trip}&type=picture")).await;
    assert_eq!(none["count"], 0);
    let without: Vec<_> =
        none["active"].as_array().unwrap().iter().map(|it| &it["without"]).collect();
    assert_eq!(without, [1, 2], "never a dead end");
    assert_eq!(none["active"][0]["label"], "Trip");

    let boat = saved[0]["id"].as_str().unwrap();
    ida.mark("PUT", boat, "opened").await;
    ida.mark("PUT", boat, "star").await;
    let all = ida.narrow("text=boat").await;
    assert_eq!(menu(&all, "starred"), some(&[("Starred", 1)]));
    assert_eq!(menu(&all, "opened").last().unwrap(), &("Never opened".into(), 3));
    let (status, _) = ida.get("/api/search/filters?type=nothing").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn people_tags_and_drives_are_choices() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let leo_id = testing::id_of(&db, "leo").await.to_string();
    ida.give(&trip, "person", &leo_id, "edit").await;
    ida.upload(&top, &[("Trip/boat.txt", "1"), ("boat too.txt", "2")]).await;
    leo.upload(&trip, &[("boat of leo.txt", "3")]).await;
    let mine = leo.top().await;
    let saved = leo.upload(&mine, &[("my boat.txt", "4")]).await;
    let (_, drive) = sam.add_drive("Family", None).await;
    sam.give(&drive, "person", &leo_id, "edit").await;
    leo.upload(&drive, &[("family boat.txt", "5")]).await;
    let tag = leo.must("POST", "/api/tags", json!({ "name": "Sea" })).await;
    let (tag, file) = (tag["id"].as_str().unwrap(), saved[0]["id"].as_str().unwrap());
    leo.must("PUT", &format!("/api/tags/{tag}/items/{file}"), Value::Null).await;

    let all = leo.narrow("text=boat").await;
    assert_eq!(menu(&all, "by"), some(&[("leo", 3), ("ida", 1)]));
    assert_eq!(menu(&all, "from"), some(&[("ida", 2), ("Sam", 1)]));
    assert_eq!(menu(&all, "in"), some(&[("My files", 1), ("Family", 1)]));
    assert_eq!(menu(&all, "tag"), some(&[("Sea", 1)]));

    let found = |label: &str, text: &str, count| (label.to_owned(), text.to_owned(), count);
    assert_eq!(
        leo.offers("boat ida").await,
        [found("Changed by ida", "boat", 1), found("Shared by ida", "boat", 2)],
        "one word can mean two things"
    );
    assert_eq!(leo.offers("boat sea").await, [found("Sea", "boat", 1)]);
    assert_eq!(leo.offers("boat Trip").await, [found("Trip", "boat", 2)]);
    assert_eq!(ida.offers("boat sea").await, [], "the tag of somebody else");
    let ida_id = testing::id_of(&db, "ida").await;
    let by_ida = leo.narrow(&format!("text=boat&by={ida_id}")).await;
    assert_eq!(by_ida["active"][0]["label"], "Changed by ida");
}

#[tokio::test]
async fn typed_words_are_offered_as_filters() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    ida.upload(&top, &[("invoice.pdf", "1"), ("invoice b.pdf", "2"), ("photo.jpg", "3")]).await;
    let found = |label: &str, text: &str, count| (label.to_owned(), text.to_owned(), count);
    assert_eq!(
        ida.offers("invoice pdf from today").await,
        [found("PDFs + Today", "invoice", 2), found("Today", "invoice pdf", 2)],
        "PDF alone finds nothing: no name has the word today"
    );
    assert_eq!(ida.offers("invoice pdf").await, [found("PDFs", "invoice", 2)]);
    assert_eq!(ida.offers("invoice from today").await, [found("Today", "invoice", 2)]);
    assert_eq!(ida.offers("today").await, [found("Today", "", 3)]);
    assert_eq!(ida.offers("invoice yesterday").await, [], "that finds nothing");
    assert_eq!(ida.offers("\"invoice pdf\"").await, [], "somebody wants exactly this");
    assert_eq!(ida.offers("invoice").await, []);

    let german = [("accept-language", "de")];
    let path = "/api/search/offers?text=invoice+heute";
    let (_, _, offers) = ida.ask("GET", path, &german, Body::empty()).await;
    let offers: Value = serde_json::from_slice(&offers).unwrap();
    let today = &offers[0]["filters"][0];
    assert_eq!((&today["label"], &today["value"]), (&json!("Heute"), &json!("today")));
}
