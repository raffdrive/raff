//! Shared drives, groups, limits, and what must never be deleted.

use axkit::axum::Router;
use axkit::axum::http::StatusCode;
use raff_db::{Db, testing};
use serde_json::{Value, json};

use crate::browser::{Browser, raff, owner, person};
use crate::bundles::form;
use crate::folders::names;

/// Sam is the admin. Ida and Leo are not.
pub async fn three() -> (Browser, Browser, Browser, Db, Router) {
    let (raff, db) = raff().await;
    let sam = owner(&raff).await;
    let (ida, leo) = (person(&db, "ida").await, person(&db, "leo").await);
    let ida = Browser::logged_in(&raff, &db, ida).await;
    let leo = Browser::logged_in(&raff, &db, leo).await;
    (sam, ida, leo, db, raff)
}

async fn id_of(db: &Db, name: &str) -> String {
    testing::id_of(db, name).await.to_string()
}

fn id(answer: &Value) -> &str {
    answer["id"].as_str().unwrap()
}

impl Browser {
    /// Sends something that has to work.
    pub async fn must(&mut self, method: &str, path: &str, body: Value) -> Value {
        let (status, answer) = self.send(method, path, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {answer}");
        answer
    }

    /// The ID of a new shared drive, and of its top folder.
    pub async fn add_drive(&mut self, name: &str, limit: Option<i64>) -> (String, String) {
        let new = json!({ "name": name, "limitBytes": limit });
        let new = self.must("POST", "/api/admin/drives", new).await;
        (id(&new).into(), new["folder"].as_str().unwrap().into())
    }

    pub async fn give(&mut self, item: &str, to: &str, who: &str, level: &str) -> StatusCode {
        let give = json!({ to: who, "level": level });
        self.send("PUT", &format!("/api/items/{item}/access"), give).await.0
    }

    async fn access(&mut self, item: &str) -> Vec<Value> {
        let access = self.get(&format!("/api/items/{item}/access")).await.1;
        access.as_array().unwrap().clone()
    }
}

#[tokio::test]
async fn a_shared_drive_belongs_to_nobody() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let (id_ida, id_leo) = (id_of(&db, "ida").await, id_of(&db, "leo").await);
    let (drive, top) = sam.add_drive("Family", None).await;
    assert_eq!(ida.names(&top).await, ["404"]);

    assert_eq!(sam.give(&top, "person", &id_ida, "manage").await, StatusCode::NO_CONTENT);
    ida.upload(&top, &[("boat.jpg", "boat")]).await;
    let (_, drives) = ida.get("/api/drives").await;
    assert_eq!(names(&drives), ["", "Family"]);
    assert_eq!((&drives[1]["isMine"], &drives[1]["level"]), (&json!(false), &json!("manage")));

    // Ida gives it to Leo, and he only looks.
    assert_eq!(ida.give(&top, "person", &id_leo, "view").await, StatusCode::NO_CONTENT);
    assert_eq!(leo.names(&top).await, ["boat.jpg"]);
    assert_eq!(leo.give(&top, "person", &id_leo, "manage").await, StatusCode::FORBIDDEN);
    assert_eq!(leo.get(&format!("/api/items/{top}/access")).await.0, StatusCode::FORBIDDEN);

    // Sam leaves the drive. Nobody sees inside without being on the list, not even an admin.
    let access = ida.access(&top).await;
    let sams = access.iter().find(|line| line["name"] == "Sam").unwrap();
    ida.must("DELETE", &format!("/api/items/{top}/access/{}", id(sams)), Value::Null).await;
    assert_eq!(sam.names(&top).await, ["404"]);
    // But if everybody left, an admin can still open it for somebody.
    testing::run(
        &db,
        "delete from access a using nodes n, drives d where n.id = a.node_id
        and d.id = n.drive_id and d.person_id is null",
    )
    .await;
    assert_eq!(sam.give(&top, "person", &id_leo, "manage").await, StatusCode::NO_CONTENT);
    assert_eq!(leo.names(&top).await, ["boat.jpg"]);

    // It is only removed when nothing is in it any more.
    let remove = format!("/api/admin/drives/{drive}");
    assert_eq!(sam.send("DELETE", &remove, Value::Null).await.0, StatusCode::CONFLICT);
    let boat = leo.get(&format!("/api/folders/{top}")).await.1["items"][0].clone();
    leo.delete(id(&boat)).await;
    assert_eq!(sam.send("DELETE", &remove, Value::Null).await.0, StatusCode::CONFLICT);
    leo.must("DELETE", &format!("/api/drives/{drive}/trash"), Value::Null).await;
    crate::cleaning::clean(&db).await;
    sam.must("DELETE", &remove, Value::Null).await;
    assert_eq!(leo.names(&top).await, ["404"]);
    // Nobody removes the own drive of a person like that.
    let mine = ida.get("/api/drives").await.1[0].clone();
    let mine = format!("/api/admin/drives/{}", id(&mine));
    assert_eq!(sam.send("DELETE", &mine, Value::Null).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_group_opens_something_for_everybody_in_it() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let (id_ida, id_leo) = (id_of(&db, "ida").await, id_of(&db, "leo").await);
    let new = json!({ "name": "Sales" });
    let group = sam.must("POST", "/api/admin/groups", new.clone()).await;
    let group = id(&group).to_owned();
    assert_eq!(sam.send("POST", "/api/admin/groups", new).await.0, StatusCode::CONFLICT);
    assert_eq!(ida.get("/api/admin/groups").await.0, StatusCode::FORBIDDEN);

    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let photos = ida.add_folder(&trip, "Photos").await;
    assert_eq!(ida.give(&trip, "group", &group, "edit").await, StatusCode::NO_CONTENT);
    assert_eq!(leo.names(&photos).await, ["404"]);
    let people = format!("/api/admin/groups/{group}/people");
    let leo_in = format!("{people}/{id_leo}");
    sam.must("PUT", &leo_in, Value::Null).await;
    assert_eq!(leo.names(&photos).await, [""; 0]);
    assert_eq!(names(&sam.get(&people).await.1), ["leo"]);
    let (_, groups) = sam.get("/api/admin/groups").await;
    assert_eq!((&groups[0]["name"], &groups[0]["people"]), (&json!("Sales"), &json!(1)));

    // On a folder inside, one can see where it comes from. It is only changed above.
    let access = ida.access(&photos).await;
    let lines: Vec<_> = access
        .iter()
        .map(|line| (line["name"].as_str().unwrap(), line["isHere"].as_bool().unwrap()))
        .collect();
    assert_eq!(lines, [("ida", false), ("Sales", false)]);
    let line = format!("/api/items/{photos}/access/{}", id(&access[1]));
    ida.must("DELETE", &line, Value::Null).await;
    assert_eq!(leo.names(&photos).await, [""; 0]);

    sam.must("DELETE", &leo_in, Value::Null).await;
    assert_eq!(leo.names(&photos).await, ["404"]);
    sam.must("PUT", &leo_in, Value::Null).await;
    sam.must("DELETE", &format!("/api/admin/groups/{group}"), Value::Null).await;
    assert_eq!(leo.names(&photos).await, ["404"]);

    // The owner stays the owner, and the own drive stays the own drive.
    let owner = ida.access(&trip).await[0].clone();
    assert_eq!(owner["level"], "owner");
    assert_eq!(ida.give(&top, "person", &id_leo, "view").await, StatusCode::CONFLICT);
    assert_eq!(ida.give(&trip, "person", &id_leo, "owner").await, StatusCode::BAD_REQUEST);
    let nobody = uuid::Uuid::now_v7().to_string();
    assert_eq!(ida.give(&trip, "person", &nobody, "view").await, StatusCode::NOT_FOUND);
    let both = json!({ "person": id_ida, "group": nobody, "level": "view" });
    let (status, _) = ida.send("PUT", &format!("/api/items/{trip}/access"), both).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn finding_somebody_to_share_with() {
    let (mut sam, mut ida, _, db, _) = three().await;
    for name in ["Sales in Leon", "Friends"] {
        sam.must("POST", "/api/admin/groups", json!({ "name": name })).await;
    }
    let (_, all) = ida.get("/api/somebody").await;
    assert_eq!(names(&all), ["Friends", "ida", "leo", "Sales in Leon", "Sam"]);
    let (_, found) = ida.get("/api/somebody?text=LEO").await;
    assert_eq!(names(&found), ["leo", "Sales in Leon"]);
    assert_eq!((&found[0]["email"], &found[1]["email"]), (&json!("leo@example.com"), &Value::Null));
    assert_eq!(names(&ida.get("/api/somebody?text=sam@ex").await.1), ["Sam"]);
    assert_eq!(names(&ida.get("/api/somebody?text=%25%00").await.1), [""; 0]);
    testing::run(&db, "update people set disabled_at = now() where name = 'leo'").await;
    assert_eq!(names(&ida.get("/api/somebody?text=leo").await.1), ["Sales in Leon"]);
}

#[tokio::test]
async fn every_drive_has_a_limit() {
    let (mut sam, mut ida, _, _, _) = three().await;
    let top = ida.top().await;
    let limit = |bytes: Value| json!({ "limitBytes": bytes });
    let of_all = "/api/admin/storage";
    sam.must("PUT", of_all, limit(json!(1000))).await;
    let settings = sam.get(of_all).await.1;
    assert_eq!((&settings["limitBytes"], &settings["isFixed"]), (&json!(1000), &json!(false)));
    assert!(settings["diskFree"].as_u64() <= settings["diskBytes"].as_u64(), "{settings}");
    assert_eq!(ida.get("/api/drives").await.1[0]["limitBytes"], 1000);
    let one = form(&json!([{ "path": "a" }]), &[&"x".repeat(2000)]);
    assert_eq!(ida.bundle(&top, one.clone()).await.0, StatusCode::INSUFFICIENT_STORAGE);

    // Its own limit counts more.
    let (_, drives) = sam.get("/api/admin/drives?text=ida@").await;
    assert_eq!(names(&drives), ["ida"]);
    let drive = format!("/api/admin/drives/{}", id(&drives[0]));
    sam.must("PUT", &drive, limit(json!(40_000_000))).await;
    assert_eq!(ida.bundle(&top, one).await.0, StatusCode::OK);
    let (_, drives) = sam.get("/api/admin/drives?text=ida@").await;
    let drive_now = (&drives[0]["usedBytes"], &drives[0]["limitBytes"]);
    assert_eq!(drive_now, (&json!(2000), &json!(40_000_000)));
    sam.must("PUT", &drive, limit(Value::Null)).await;
    let more = form(&json!([{ "path": "b" }]), &["1"]);
    assert_eq!(ida.bundle(&top, more).await.0, StatusCode::INSUFFICIENT_STORAGE);
    sam.must("PUT", of_all, limit(Value::Null)).await;
    ida.upload(&top, &[("b", "1")]).await;

    let wrong = sam.send("PUT", of_all, limit(json!(-1))).await.0;
    assert_eq!(wrong, StatusCode::BAD_REQUEST);
    assert_eq!(ida.send("PUT", of_all, limit(json!(1))).await.0, StatusCode::FORBIDDEN);
    sam.add_drive("Family", None).await;
    assert_eq!(names(&sam.get("/api/admin/drives").await.1), ["Family"], "without a search");
}

#[tokio::test]
async fn what_must_be_kept_is_never_deleted() {
    let (mut sam, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let files = [("Case/a", "a"), ("Case/b", "b"), ("c", "c")];
    ida.upload(&top, &files).await;
    ida.upload(&top, &[("Case/a", "newer")]).await;
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    let case = id(&folder["items"][0]).to_owned();
    let keep = json!({ "item": case, "reason": "case 7" });
    assert_eq!(ida.send("POST", "/api/admin/keeps", keep.clone()).await.0, StatusCode::FORBIDDEN);
    let keep = sam.must("POST", "/api/admin/keeps", keep).await;
    let (_, keeps) = sam.get("/api/admin/keeps").await;
    assert_eq!((&keeps[0]["name"], &keeps[0]["drive"]), (&json!("Case"), &json!("ida")));

    // Ida deletes one of them first, then the folder, and then both for ever.
    let (_, inside) = ida.get(&format!("/api/folders/{case}")).await;
    ida.delete(id(&inside["items"][0])).await;
    ida.delete(&case).await;
    ida.delete(id(&folder["items"][1])).await;
    let drive = ida.get("/api/drives").await.1[0].clone();
    let trash = format!("/api/drives/{}/trash", id(&drive));
    ida.must("DELETE", &trash, Value::Null).await;
    assert_eq!(ida.get(&trash).await.1["items"], json!([]), "nothing looks different for her");
    testing::run(&db, "update versions set replaced_at = replaced_at - interval '40 days'").await;
    crate::cleaning::clean(&db).await;
    let left = testing::texts(&db, "select name from nodes order by name collate by_name").await;
    assert_eq!(left, ["", "a", "b", "Case"]);
    assert_eq!(testing::count(&db, "select count(*) from versions").await, 3, "also the older one");

    sam.must("DELETE", &format!("/api/admin/keeps/{}", id(&keep)), Value::Null).await;
    crate::cleaning::clean(&db).await;
    assert_eq!(testing::count(&db, "select count(*) from nodes").await, 1);
}

/// Deleted, then its folder too, and then taken back to somewhere else: so it would not be kept any
/// more.
#[tokio::test]
async fn nobody_gets_it_out_through_the_trash() {
    let (mut sam, mut ida, _, _, _) = three().await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("Case/proof", "proof")]).await;
    let proof = id(&saved[0]).to_owned();
    let case = ida.get(&format!("/api/folders/{top}")).await.1["items"][0].clone();
    let keep = json!({ "item": id(&case), "reason": "case 7" });
    sam.must("POST", "/api/admin/keeps", keep).await;
    ida.delete(&proof).await;
    ida.delete(id(&case)).await;
    let back = |item: &str| format!("/api/items/{item}/restore");
    let (status, _) = ida.send("POST", &back(&proof), Value::Null).await;
    assert_eq!((status, ida.names(&top).await), (StatusCode::CONFLICT, vec![]));
    ida.must("POST", &back(id(&case)), Value::Null).await;
    ida.must("POST", &back(&proof), Value::Null).await;
    assert_eq!(ida.names(id(&case)).await, ["proof"], "together with its folder");
}

/// An admin who is not one of its people opens it, for example for themselves.
#[tokio::test]
async fn opening_a_shared_drive_as_an_admin_needs_a_new_login() {
    let (mut sam, mut ida, _, db, _) = three().await;
    let (id_ida, id_sam) = (id_of(&db, "ida").await, id_of(&db, "Sam").await);
    let (_, top) = sam.add_drive("Family", None).await;
    sam.give(&top, "person", &id_ida, "manage").await;
    let long_ago = "update sessions set confirmed_at = now() - interval '1 day'";
    testing::run(&db, long_ago).await;
    assert_eq!(sam.give(&top, "person", &id_ida, "manage").await, StatusCode::NO_CONTENT, "theirs");
    let access = ida.access(&top).await;
    let sams = access.iter().find(|line| line["name"] == "Sam").unwrap();
    ida.must("DELETE", &format!("/api/items/{top}/access/{}", id(sams)), Value::Null).await;
    assert_eq!(sam.access(&top).await.len(), 1, "an admin sees who is in it");
    let opens = sam.give(&top, "person", &id_sam, "view").await;
    assert_eq!(opens, StatusCode::PRECONDITION_REQUIRED);
}
