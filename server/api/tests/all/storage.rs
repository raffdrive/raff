//! What takes the space.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::folders::names;
use crate::sharing::three;

#[tokio::test]
async fn what_takes_the_space() {
    let (mut sam, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let big = "x".repeat(1000);
    let files =
        [("Trip/a", big.as_str()), ("Trip/again", &big), ("Trip/Day 1/b", "12345"), ("c", "123")];
    ida.upload(&top, &files).await;
    ida.upload(&top, &[("Old/d", "1234567"), ("Old/same", "12345"), ("e", "12")]).await;
    let path = format!("/api/drives/{}/storage", ida.my_drive().await);
    let parts = async |ida: &mut crate::browser::Browser| {
        let (status, all) = ida.get(&path).await;
        assert_eq!(status, StatusCode::OK, "{all}");
        let bytes = ["usedBytes", "fileBytes", "versionBytes", "trashBytes"]
            .map(|key| all[key].as_i64().unwrap());
        assert_eq!(bytes[0], ida.used().await[0]);
        (bytes, all)
    };
    let (bytes, all) = parts(&mut ida).await;
    assert_eq!(bytes, [1017, 1017, 0, 0], "the same bytes count once");
    assert_eq!(names(&all["files"])[2..], ["d", "b", "same", "c", "e"]);
    assert_eq!(names(&all["folders"]), ["Trip", "Old", "Day 1"]);
    assert_eq!(all["folders"][0]["bytes"], 2005);

    // An older version, then the same bytes as a file: then it is not only an older version.
    ida.upload(&top, &[("c", "4")]).await;
    assert_eq!(parts(&mut ida).await.0, [1018, 1015, 3, 0]);
    ida.upload(&top, &[("f", "123")]).await;
    assert_eq!(parts(&mut ida).await.0, [1018, 1018, 0, 0]);

    // Into the trash. "same" is the same as "b", which is still there.
    let old = ida.inside(&top, "Old").await;
    ida.delete(&old).await;
    let (bytes, all) = parts(&mut ida).await;
    assert_eq!(bytes, [1018, 1011, 0, 7]);
    assert_eq!(names(&all["files"])[2..], ["b", "f", "e", "c"]);
    assert_eq!(names(&all["folders"]), ["Trip", "Day 1"]);
    let e = ida.inside(&top, "e").await;
    ida.upload(&top, &[("e", "new")]).await;
    ida.delete(&e).await;
    assert_eq!(parts(&mut ida).await.0, [1021, 1009, 0, 12], "with its older versions");

    // Only for those who may change something there.
    assert_eq!(sam.get(&path).await.0, StatusCode::NOT_FOUND);
    let (drive, family) = sam.add_drive("Family", None).await;
    let ida_id = testing::id_of(&db, "ida").await.to_string();
    sam.give(&family, "person", &ida_id, "view").await;
    let path = format!("/api/drives/{drive}/storage");
    assert_eq!(ida.get(&path).await.0, StatusCode::FORBIDDEN);
    sam.give(&family, "person", &ida_id, "edit").await;
    let (_, empty) = ida.get(&path).await;
    assert_eq!((&empty["usedBytes"], &empty["files"]), (&json!(0), &json!([])));
    assert_eq!(empty["folders"], Value::Array(vec![]));
}
