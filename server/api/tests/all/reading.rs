//! What is written in scans and photos can be found, if an admin wants that. Needs the models:
//! `tests/models.sh`.

use axkit::axum::http::StatusCode;
use raff_api::env::Search;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::{Browser, disk, owner, person};
use crate::looking::{PHOTO, learned};

pub const NOTE: &[u8] = include_bytes!("../../../helper/tests/files/note.png");
const SCAN: &[u8] = include_bytes!("../../../helper/tests/files/scan.pdf");

const LEFT: &str = "select count(*) from contents where looked is null or may_have_writing";

impl Browser {
    async fn written(&mut self, words: &str) -> Vec<Value> {
        let (_, inside) = self.get(&format!("/api/search/inside?text={words}")).await;
        inside["files"].as_array().unwrap().clone()
    }

    async fn turn_reading(&mut self, is_on: bool) -> StatusCode {
        self.send("PUT", "/api/admin/tasks/reading", json!({ "isOn": is_on })).await.0
    }

    async fn reading(&mut self) -> Value {
        self.get("/api/admin/tasks").await.1["reading"].clone()
    }
}

#[tokio::test]
async fn what_is_written_in_a_scan() {
    let (mut lit, learning) = learned().await;
    let reading = raff_api::reading::run(lit.looking.clone(), lit.db.clone(), disk());
    let reading = tokio::spawn(reading);
    let mut sam = owner(&lit.ida.raff()).await;
    let top = lit.top.clone();
    lit.ida.upload_bytes(&top, "note.png", NOTE).await;
    lit.ida.upload_bytes(&top, "scan.pdf", SCAN).await;
    lit.ida.upload_bytes(&top, "photo.heic", PHOTO).await;
    lit.ida.upload(&top, &[("a.txt", "The lighthouse is closed.")]).await;
    lit.looked().await;

    // Nobody asked for it, so nothing is read.
    let now = sam.reading().await;
    assert_eq!((&now["isOn"], &now["isFixed"]), (&json!(false), &json!(false)));
    assert_eq!(now["task"]["left"], 3);
    assert_eq!(lit.ida.written("lighthouse").await.len(), 1);
    assert_eq!(lit.ida.turn_reading(true).await, StatusCode::FORBIDDEN);

    assert_eq!(sam.turn_reading(true).await, StatusCode::NO_CONTENT);
    lit.until(LEFT).await;
    lit.learned().await;
    assert_eq!(sam.reading().await["task"]["left"], 0);
    assert_eq!(lit.ida.written("lighthouse").await.len(), 3);
    let warranty = lit.ida.written("warranty").await;
    assert_eq!((&warranty[0]["name"], &warranty[0]["page"]), (&json!("scan.pdf"), &json!(2)));
    // It also knows what they are about now.
    let (_, similar) = lit.ida.get("/api/search/similar?text=Quittung+Reparatur+Leuchtturm").await;
    assert!(similar["files"].as_array().unwrap().iter().any(|it| it["name"] == "note.png"));

    // Whoever may not open it does not find it, and off means that nothing new is read.
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.raff, &lit.db, leo).await;
    assert_eq!(leo.written("warranty").await.len(), 0);
    assert_eq!(sam.turn_reading(false).await, StatusCode::NO_CONTENT);
    let home = leo.top().await;
    leo.upload_bytes(&home, "copy.png", NOTE).await;
    leo.upload_bytes(&home, "new.png", &[NOTE, b"another one"].concat()).await;
    lit.looked().await;
    assert_eq!(testing::count(&lit.db, LEFT).await, 1);
    assert_eq!(leo.written("lighthouse").await.len(), 1, "somebody read the same bytes before");
    assert_eq!(lit.ida.written("lighthouse").await.len(), 3);
    reading.abort();
    learning.abort();
}

#[tokio::test]
async fn an_environment_variable_decides() {
    let db = testing::ready().await;
    let fixed = |read_pictures, meaning| Search { read_pictures, meaning };
    fixed(Some(true), Some(false)).start(&db).await.unwrap();
    Search::default().start(&db).await.unwrap();
    assert!(raff_db::reading::is_on(&db).await.unwrap(), "nothing says that it has to stop");
    assert!(!raff_db::learning::is_on(&db).await.unwrap());
    fixed(Some(false), Some(true)).start(&db).await.unwrap();
    assert!(!raff_db::reading::is_on(&db).await.unwrap());
    assert!(raff_db::learning::is_on(&db).await.unwrap());
}
