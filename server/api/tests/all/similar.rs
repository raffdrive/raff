//! Finding files by what they are about. Needs the model: `tests/models.sh`.

use axkit::axum::http::StatusCode;
use raff_api::{learning, reading};
use raff_db::testing;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, disk, owner, person};
use crate::cleaning::{clean, later};
use crate::folders::allow;
use crate::looking::{PHOTO, learned};
use crate::reading::NOTE;

const RENT: &str = "Lease agreement. The landlord lets to the tenant the flat at 14 Park Road for \
    twelve months. The rent of 950 pounds is due on the first day of each month.";
const MIETE: &str = "Mietvertrag. Zwischen dem Vermieter und der Mieterin wird folgender Vertrag \
    geschlossen. Vermietet wird die Wohnung im zweiten Stock. Die monatliche Miete beträgt 780 Euro.";
const BREAD: &str = "Banana bread. Mash three ripe bananas. Mix with melted butter, sugar and an \
    egg. Add flour and baking soda. Bake for one hour at 175 degrees.";
const DOG: &str = "Pet passport. Name Balu, Labrador, male, born in February. The rabies shot is \
    valid for three years. Microchip on the left side of the neck.";

const FORGOTTEN: &str = "select count(*) from forgotten_contents";

impl Browser {
    async fn similar(&mut self, filters: &str) -> Vec<String> {
        let (_, similar) = self.get(&format!("/api/search/similar?{filters}")).await;
        assert_eq!(similar["unread"], 0, "{similar}");
        names(&similar["files"])
    }
}

fn names(files: &Value) -> Vec<String> {
    let files = files.as_array().unwrap().iter();
    files.map(|it| it["name"].as_str().unwrap().to_owned()).collect()
}

#[tokio::test]
async fn other_words_and_other_languages() {
    let (mut lit, learning) = learned().await;
    let (top, ida) = (lit.top.clone(), &mut lit.ida);
    let home = ida.add_folder(&top, "Home").await;
    let files = [("Home/a.txt", RENT), ("b.txt", MIETE), ("c.txt", BREAD), ("Home/d.txt", DOG)];
    ida.upload(&top, &files).await;
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.raff, &lit.db, leo).await;
    lit.learned().await;
    let ida = &mut lit.ida;

    let mut both = ida.similar("text=apartment+contract").await;
    both.sort();
    assert_eq!(both, ["a.txt", "b.txt"], "neither has one of these words");
    assert_eq!(
        ida.similar("text=%D8%B9%D9%82%D8%AF+%D8%A5%D9%8A%D8%AC%D8%A7%D8%B1").await.len(),
        2
    );
    assert_eq!(ida.similar("text=Kuchen+backen").await, ["c.txt"]);
    assert_eq!(ida.similar(&format!("text=apartment+contract&in={home}")).await, ["a.txt"]);
    assert_eq!(ida.similar("text=apartment+contract&type=picture").await, [""; 0]);
    for nothing in ["text=quantum+physics", "text=%22Kuchen+backen%22", "text=12", "text="] {
        assert_eq!(ida.similar(nothing).await, [""; 0], "{nothing}");
    }

    // What is written there, for the row in the list.
    let (_, similar) = ida.get("/api/search/similar?text=Kuchen+backen").await;
    assert!(similar["files"][0]["text"][0].as_str().unwrap().starts_with("Banana bread."));

    // Only what somebody may open, and at once.
    assert_eq!(leo.similar("text=apartment+contract").await, [""; 0]);
    allow(&lit.db, "leo", &home, 10).await;
    assert_eq!(leo.similar("text=apartment+contract").await, ["a.txt"]);
    ida.delete(&home).await;
    assert_eq!(leo.similar("text=apartment+contract").await, [""; 0]);
    learning.abort();
}

#[tokio::test]
async fn more_like_this() {
    let (mut lit, learning) = learned().await;
    let top = lit.top.clone();
    lit.ida.upload(&top, &[("a.txt", RENT), ("b.txt", MIETE), ("c.txt", BREAD)]).await;
    lit.learned().await;
    let rent = lit.item("a.txt").await["id"].as_str().unwrap().to_owned();
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.raff, &lit.db, leo).await;
    let ida = &mut lit.ida;
    let like = format!("like={rent}");
    assert_eq!(ida.similar(&like).await, ["b.txt"], "not the file itself");
    let (_, narrow) = ida.get(&format!("/api/search/filters?{like}")).await;
    assert_eq!(
        (narrow["count"].as_i64(), &narrow["active"][0]["label"]),
        (Some(1), &"Similar to a.txt".into())
    );
    assert_eq!(ida.list(&format!("search?{like}")).await, [""; 0], "that is another list");
    assert_eq!(leo.get(&format!("/api/search/similar?{like}")).await.0, 404);

    let copy = format!("{RENT} A copy.");
    ida.upload(&top, &[("d.txt", &copy)]).await;
    lit.learned().await;
    let ida = &mut lit.ida;
    assert_eq!(ida.similar(&like).await, ["d.txt", "b.txt"], "a copy does not hide the others");

    // A new version is about something else.
    ida.upload(&top, &[("b.txt", DOG)]).await;
    lit.learned().await;
    assert_eq!(lit.ida.similar(&like).await, ["d.txt"]);
    learning.abort();
}

#[tokio::test]
async fn program_code_is_only_found_by_its_words() {
    let (mut lit, learning) = learned().await;
    let top = lit.top.clone();
    lit.ida.upload(&top, &[("a.js", BREAD), ("b.min.CSS", BREAD), ("c.js.map", BREAD)]).await;
    lit.learned().await;
    assert_eq!(lit.ida.similar("text=Kuchen+backen").await, [""; 0]);
    let (_, inside) = lit.ida.get("/api/search/inside?text=banana").await;
    assert_eq!(names(&inside["files"]).len(), 3);

    // The same bytes under a name for people.
    lit.ida.upload(&top, &[("d.json", MIETE), ("d.txt", MIETE)]).await;
    lit.learned().await;
    assert_eq!(lit.ida.similar("text=apartment+contract").await.len(), 2);
    learning.abort();
}

#[tokio::test]
async fn an_admin_turns_it_off() {
    let (mut lit, learning) = learned().await;
    let mut sam = owner(&lit.ida.raff()).await;
    let top = lit.top.clone();
    lit.ida.upload(&top, &[("a.txt", RENT), ("b.txt", MIETE)]).await;
    lit.learned().await;
    let rent = lit.item("a.txt").await["id"].as_str().unwrap().to_owned();
    let turn = "/api/admin/tasks/learning";
    let off = json!({ "isOn": false });
    assert_eq!(lit.ida.send("PUT", turn, off.clone()).await.0, StatusCode::FORBIDDEN);
    assert_eq!(sam.send("PUT", turn, off).await.0, StatusCode::NO_CONTENT);
    assert_eq!(lit.ida.similar("text=apartment+contract").await, [""; 0]);
    let like = format!("/api/search/similar?like={rent}");
    assert_eq!(lit.ida.get(&like).await.0, StatusCode::CONFLICT);

    // Nothing new is learned, and nobody waits for that.
    lit.ida.upload(&top, &[("c.txt", BREAD)]).await;
    lit.looked().await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let now = sam.get("/api/admin/tasks").await.1["learning"].clone();
    assert_eq!((&now["isOn"], &now["isFixed"]), (&json!(false), &json!(false)));
    assert_eq!(now["task"]["left"], 1);
    // Only the beginning of a huge file is learned, so it is not more work than a long one.
    let left = raff_db::learning::left(&lit.db).await.unwrap();
    assert_eq!((left.files, left.work), (1, 900));
    testing::run(&lit.db, "update contents set bytes = 5000000000 where not is_learned").await;
    assert_eq!(raff_db::learning::left(&lit.db).await.unwrap().work, 180_000);
    assert_eq!(lit.ida.similar("text=Kuchen+backen").await, [""; 0]);

    // What it learned before is still there.
    sam.must("PUT", turn, json!({ "isOn": true })).await;
    assert_eq!(
        names(&lit.ida.get("/api/search/similar?text=apartment+contract").await.1["files"]).len(),
        2
    );
    lit.learned().await;
    assert_eq!(lit.ida.similar("text=Kuchen+backen").await, ["c.txt"]);

    let own = sam.get("/api/admin/storage/own").await.1;
    for part in ["database", "words", "meanings"] {
        assert!(own[part].as_u64().unwrap() > 0, "{part}: {own}");
    }
    assert_eq!(own["previews"], 0);
    learning.abort();
}

/// The cache is no part of a backup. What the files are about and what is written in scans is.
#[tokio::test]
async fn after_a_restore_nothing_is_learned_again() {
    let (mut lit, learning) = learned().await;
    let reading = tokio::spawn(reading::run(lit.looking.clone(), lit.db.clone(), disk()));
    raff_db::reading::turn(&lit.db, true).await.unwrap();
    let top = lit.top.clone();
    lit.ida.upload(&top, &[("a.txt", RENT), ("b.txt", BREAD)]).await;
    lit.ida.upload_bytes(&top, "note.png", NOTE).await;
    lit.ida.upload_bytes(&top, "photo.heic", PHOTO).await;
    let left = "select count(*) from contents
                where looked is null or may_have_writing or not is_learned";
    lit.until(left).await;
    learning.abort();
    reading.abort();
    let known = "select (select count(*) from meanings) * 10 + (select count(*) from writings)";
    assert_eq!(testing::count(&lit.db, known).await, 32, "the photo has nothing written on it");

    // A mark in what is kept: whoever learned or read it again would not have it.
    testing::run(&lit.db, "update meanings set about = about || about").await;
    testing::run(&lit.db, "update writings set text = text || ' giraffe' where text <> ''").await;
    let bytes = "select sum(octet_length(about)) from meanings";
    let marked = testing::count(&lit.db, bytes).await;
    lit.lose_the_cache().await;
    assert_eq!(lit.pictures(), 0);
    let learning = tokio::spawn(learning::run(lit.looking.clone(), lit.db.clone()));
    let reading = tokio::spawn(reading::run(lit.looking.clone(), lit.db.clone(), disk()));
    let wait = async {
        loop {
            let (_, similar) = lit.ida.get("/api/search/similar?text=apartment+contract").await;
            let (_, inside) = lit.ida.get("/api/search/inside?text=giraffe").await;
            if names(&similar["files"]) == ["a.txt"] && names(&inside["files"]) == ["note.png"] {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    assert!(timeout(Duration::from_secs(30), wait).await.is_ok());
    lit.until(left).await;
    assert_eq!(testing::count(&lit.db, bytes).await, marked);
    assert_eq!(testing::count(&lit.db, known).await, 32);

    // The same bytes are in another drive, and then nobody has them any more.
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.ida.raff(), &lit.db, leo).await;
    let home = leo.top().await;
    let copy = leo.upload(&home, &[("c.txt", RENT)]).await;
    lit.learned().await;
    assert_eq!(leo.similar("text=apartment+contract").await, ["c.txt"]);
    assert_eq!(testing::count(&lit.db, bytes).await, marked, "it was known");
    let mine = lit.item("a.txt").await;
    lit.ida.throw_away(&mine).await;
    later(&lit.db).await;
    clean(&lit.db).await;
    lit.until(FORGOTTEN).await;
    assert_eq!(testing::count(&lit.db, known).await, 32, "leo still has it");
    leo.throw_away(&copy[0]).await;
    later(&lit.db).await;
    clean(&lit.db).await;
    lit.until(FORGOTTEN).await;
    assert_eq!(testing::count(&lit.db, known).await, 22);
    learning.abort();
    reading.abort();
}
