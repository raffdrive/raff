//! The search: names, and what can be narrowed down. What is inside the files is in looking.rs.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::{Browser, person};
use crate::folders::{allow, ida};
use crate::looking::lit;
use crate::sharing::three;

#[tokio::test]
async fn the_search_finds_only_what_i_may_open() {
    let (mut ida, db) = ida().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let top = ida.top().await;
    let files = [
        ("Boats/Summer trip.jpg", "1"),
        ("Boats/old boat.jpg", "2"),
        ("Boat plan.pdf", "3"),
        ("Boats/100%_sure.txt", "4"),
        ("Secret/boat.key", "5"),
        ("Caf\u{e9}.txt", "6"),
    ];
    ida.upload(&top, &files).await;
    let find = |text: &str| {
        format!("search?text={}", text.replace('%', "%25").replace(' ', "+").replace('"', "%22"))
    };

    let found = ida.list(&find("boat")).await;
    assert_eq!(found.len(), 4);
    assert!(found[..3].iter().all(|name| name.to_lowercase().starts_with("boat")), "{found:?}");
    assert_eq!(ida.list(&find("jpg trip SUM")).await, ["Summer trip.jpg"], "in any order");
    assert_eq!(ida.list(&find("\"summer trip\"")).await, ["Summer trip.jpg"], "in quotes");
    assert_eq!(ida.list(&find("\"trip summer\"")).await, [""; 0]);
    assert_eq!(ida.list(&find("bo")).await.len(), 3, "two letters: only how it begins");
    assert_eq!(ida.list(&find("100%_s")).await, ["100%_sure.txt"]);
    assert_eq!(ida.list(&find("%")).await, [""; 0]);
    assert_eq!(ida.list(&find("cafe\u{301}")).await, ["Café.txt"]);
    for nothing in ["", "+", "%00", "nowhere"] {
        assert_eq!(ida.list(&format!("search?text={nothing}")).await, [""; 0]);
    }
    let (_, found) = ida.get(&format!("/api/{}", find("summer"))).await;
    assert_eq!(found[0]["folder"]["name"], "Boats");

    assert_eq!(leo.list(&find("boat")).await, [""; 0]);
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    let boats = folder["items"][0]["id"].as_str().unwrap();
    allow(&db, "leo", boats, 10).await;
    assert_eq!(leo.list(&find("boat")).await, ["Boats", "old boat.jpg"]);
    ida.delete(boats).await;
    assert_eq!(leo.list(&find("boat")).await, [""; 0]);
    assert_eq!(ida.list(&find("jpg")).await, [""; 0], "its folder is in the trash");
}

/// Leo may open one small folder in a drive with very many files that fit.
#[tokio::test]
async fn the_search_finds_the_few_among_very_many() {
    let (mut ida, db) = ida().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let top = ida.top().await;
    ida.add_folder(&top, "Many").await;
    let many = "insert into nodes (drive_id, parent_id, kind, name)
        select drive_id, id, 'folder', 'Photo ' || n from nodes, generate_series(1, 10001) n
        where name = 'Many'";
    testing::run(&db, many).await;
    let few = ida.add_folder(&top, "Few").await;
    ida.upload(&few, &[("Day 1/photo.jpg", "sea")]).await;
    allow(&db, "leo", &few, 10).await;
    assert_eq!(leo.list("search?text=photo").await, ["photo.jpg"]);
}

impl Browser {
    async fn search(&mut self, filters: &str) -> Vec<String> {
        self.list(&format!("search?{filters}")).await
    }
}

#[tokio::test]
async fn only_in_one_folder() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let files = [("Work/plan.txt", "1"), ("Work/2025/Old/plan b.txt", "2"), ("plan c.txt", "3")];
    ida.upload(&top, &files).await;
    let of = |name| testing::ids(&db, name);
    let work = of("select id from nodes where name = 'Work'").await[0].to_string();
    let old = of("select id from nodes where name = 'Old'").await[0].to_string();
    assert_eq!(ida.search("text=plan").await.len(), 3);
    assert_eq!(ida.search(&format!("text=plan&in={work}")).await.len(), 2);
    assert_eq!(ida.search(&format!("text=plan&in={old}")).await, ["plan b.txt"]);
    assert_eq!(ida.search(&format!("text=plan&in={top}")).await.len(), 3, "the whole drive");
    assert_eq!(ida.search(&format!("text=2025&in={work}")).await, ["2025"], "folders too");
    assert_eq!(ida.search(&format!("in={work}")).await, [""; 0], "nobody asked for anything");
    assert_eq!(ida.search(&format!("in={work}&type=text")).await.len(), 2);

    // Nobody can ask about a folder that is closed.
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let closed = leo.get(&format!("/api/search?text=plan&in={work}")).await;
    assert_eq!(closed.0, StatusCode::NOT_FOUND);
    allow(&db, "leo", &old, 10).await;
    assert_eq!(leo.search("text=plan").await, ["plan b.txt"]);
    assert_eq!(leo.search(&format!("text=plan&in={old}")).await, ["plan b.txt"]);

    // Moving a folder needs no new reading.
    ida.change(&old, json!({ "folder": top })).await;
    assert_eq!(ida.search(&format!("text=plan&in={work}")).await, ["plan.txt"]);
}

#[tokio::test]
async fn a_file_is_what_its_name_or_its_bytes_say() {
    let mut lit = lit().await;
    let pdf = include_str!("../../../helper/tests/files/letter.pdf");
    let files = [
        ("a.JPG", "\0"),
        ("b.xlsx", "\0\0"),
        ("letter", pdf),
        ("notes.md", "4"),
        ("x.dat", "\u{1}"),
    ];
    let saved = lit.ida.upload(&lit.top, &files).await;
    lit.looked().await;
    let ida = &mut lit.ida;
    assert_eq!(ida.search("type=picture").await, ["a.JPG"]);
    assert_eq!(ida.search("type=sheet").await, ["b.xlsx"]);
    assert_eq!(ida.search("type=pdf").await, ["letter"], "whatever its name is");
    assert_eq!(ida.search("type=.md").await, ["notes.md"]);
    assert_eq!(ida.search("type=folder").await, [""; 0]);
    assert_eq!(ida.search("type=pdf&text=nowhere").await, [""; 0]);

    // It stays right with a new name, with the same bytes once more, and as a copy.
    ida.change(saved[1]["id"].as_str().unwrap(), json!({ "name": "b.mp3" })).await;
    assert_eq!(ida.search("type=sound").await, ["b.mp3"]);
    ida.upload(&lit.top, &[("again", pdf)]).await;
    let mut found = ida.search("type=pdf").await;
    found.sort();
    assert_eq!(found, ["again", "letter"], "nobody has to look into it again");

    for wrong in ["type=boat", "date=soon", "size=big", "opened=2026-13", "type=.%00"] {
        assert_eq!(ida.get(&format!("/api/search?{wrong}")).await.0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn by_day_and_by_size() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    ida.upload(&top, &[("new.txt", "1"), ("old.txt", "12345"), ("late.txt", "123")]).await;
    let old = "update nodes set changed_at = '2025-03-14 12:00Z' where name = 'old.txt'";
    testing::run(&db, old).await;
    let late = "update nodes set changed_at = '2024-12-31 23:30Z' where name = 'late.txt'";
    testing::run(&db, late).await;
    assert_eq!(ida.search("date=today").await, ["new.txt"]);
    assert_eq!(ida.search("date=last-7-days&type=text").await, ["new.txt"]);
    assert_eq!(ida.search("date=2025-03").await, ["old.txt"]);
    assert_eq!(ida.search("date=2025-03-10..2025-03-14").await, ["old.txt"]);
    assert_eq!(ida.search("date=..2025-03-13").await, ["late.txt"]);
    assert_eq!(ida.search("date=2025").await, ["old.txt"]);
    // Then it is the new year already in Berlin.
    assert_eq!(ida.search("date=2025&zone=Europe/Berlin").await, ["old.txt", "late.txt"]);
    assert_eq!(ida.search("date=2025&zone=Nowhere/Land").await, ["old.txt"]);
    assert_eq!(ida.search("date=2025&zone=%00").await, ["old.txt"]);

    assert_eq!(ida.search("size=2-4").await, ["late.txt"]);
    assert_eq!(ida.search("size=3-").await, ["old.txt", "late.txt"], "the newest first");
    assert_eq!(ida.search("size=-1").await, ["new.txt"], "a folder has no size");
}

#[tokio::test]
async fn by_what_somebody_remembers() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("a.txt", "a"), ("b.txt", "b"), ("Trip/c.txt", "c")]).await;
    let [a, b] = [0, 1].map(|n| saved[n]["id"].as_str().unwrap().to_owned());
    ida.mark("PUT", &a, "star").await;
    ida.mark("PUT", &a, "opened").await;
    ida.mark("PUT", &b, "opened").await;
    let long_ago = "update person_nodes set opened_at = '2025-03-14' where starred_at is null";
    testing::run(&db, long_ago).await;
    assert_eq!(ida.search("starred=true").await, ["a.txt"]);
    assert_eq!(ida.search("opened=today").await, ["a.txt"]);
    assert_eq!(ida.search("opened=2025-03").await, ["b.txt"], "nobody forgets this");
    assert_eq!(ida.search("opened=2025-03&starred=true").await, [""; 0]);
    assert_eq!(ida.search("opened=never").await, ["c.txt"], "folders are not opened");

    let tag = ida.must("POST", "/api/tags", json!({ "name": "Bills" })).await;
    let tag = tag["id"].as_str().unwrap();
    ida.must("PUT", &format!("/api/tags/{tag}/items/{b}"), Value::Null).await;
    assert_eq!(ida.search(&format!("tag={tag}")).await, ["b.txt"]);
    assert_eq!(ida.search(&format!("tag={tag}&starred=true")).await, [""; 0]);

    let trip = testing::ids(&db, "select id from nodes where name = 'Trip'").await[0].to_string();
    let [ida_id, leo_id] = [testing::id_of(&db, "ida").await, testing::id_of(&db, "leo").await];
    ida.give(&trip, "person", &leo_id.to_string(), "edit").await;
    leo.upload(&trip, &[("from leo.txt", "l")]).await;
    let mine = leo.top().await;
    leo.upload(&mine, &[("own.txt", "o")]).await;
    assert_eq!(leo.search(&format!("from={ida_id}&type=text")).await, ["from leo.txt", "c.txt"]);
    assert_eq!(leo.search(&format!("from={leo_id}&type=text")).await, [""; 0]);
    assert_eq!(ida.search(&format!("by={leo_id}")).await, ["from leo.txt"]);
    assert_eq!(leo.search(&format!("tag={tag}")).await, [""; 0], "the tag of somebody else");
}

/// The newest ones are all in a deleted folder.
#[tokio::test]
async fn what_is_deleted_hides_nothing_else() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let gone = ida.add_folder(&top, "Gone").await;
    let many = "insert into nodes (drive_id, parent_id, kind, name)
        select drive_id, id, 'file', n || '.jpg' from nodes, generate_series(1, 1100) n
        where name = 'Gone'";
    testing::run(&db, many).await;
    ida.upload(&top, &[("sea.jpg", "sea")]).await;
    testing::run(&db, "update nodes set changed_at = '2020-01-01' where name = 'sea.jpg'").await;
    assert_eq!(ida.search("type=picture").await.len(), 100);
    assert_eq!(ida.search("type=picture&skip=1000").await.len(), 100);
    assert_eq!(ida.search("type=picture&skip=1100").await, ["sea.jpg"]);
    ida.delete(&gone).await;
    assert_eq!(ida.search("type=picture").await, ["sea.jpg"]);
}

#[tokio::test]
async fn a_search_can_be_saved() {
    let (_, mut ida, mut leo, _, _) = three().await;
    let top = ida.top().await;
    ida.upload(&top, &[("a.pdf", "\0"), ("b.jpg", "\u{1}")]).await;
    let new = json!({ "name": " My PDFs ", "filters": "type=pdf&date=last-7-days" });
    let saved = ida.must("POST", "/api/searches", new.clone()).await;
    let saved = format!("/api/searches/{}", saved["id"].as_str().unwrap());
    let (_, all) = ida.get("/api/searches").await;
    assert_eq!((&all[0]["name"], &all[0]["filters"]), (&json!("My PDFs"), &new["filters"]));
    let filters = all[0]["filters"].as_str().unwrap().to_owned();
    assert_eq!(ida.search(&filters).await, ["a.pdf"]);
    ida.upload(&top, &[("c.pdf", "\u{2}")]).await;
    assert_eq!(ida.search(&filters).await.len(), 2, "it keeps itself up to date");

    // Everybody has their own.
    assert_eq!(leo.get("/api/searches").await.1, json!([]));
    let name = json!({ "name": "Leo was here" });
    assert_eq!(leo.send("PATCH", &saved, name.clone()).await.0, StatusCode::NOT_FOUND);
    leo.send("DELETE", &saved, Value::Null).await;
    ida.must("PATCH", &saved, json!({ "name": "Papers" })).await;
    assert_eq!(ida.get("/api/searches").await.1[0]["name"], "Papers");
    ida.must("PATCH", &saved, json!({ "filters": "type=picture" })).await;
    let now = ida.get("/api/searches").await.1[0].clone();
    assert_eq!((&now["name"], &now["filters"]), (&json!("Papers"), &json!("type=picture")));
    let (status, _) = ida.send("PATCH", &saved, json!({ "filters": "type=boat" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    for (name, filters) in
        [("", "type=pdf"), ("x", "type=boat"), ("x", "in=1"), ("x", &format!("in={top}"))]
    {
        let new = json!({ "name": name, "filters": filters });
        let (status, _) = leo.send("POST", "/api/searches", new).await;
        assert!(status.is_client_error(), "{name} {filters}: {status}");
    }
    ida.must("DELETE", &saved, Value::Null).await;
    assert_eq!(ida.get("/api/searches").await.1, json!([]));
}
