//! Looking inside files: their words can be found, and there are small pictures of them.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::{HeaderMap, StatusCode, header};
use raff_api::env::Sso;
use raff_api::looking::Looking;
use raff_api::scanning::Scanning;
use raff_core::cache::Cache;
use raff_core::helper::Helper;
use raff_core::key;
use raff_core::search::{Wanted, key as key_of};
use raff_db::{Db, testing};
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, disk, owner, person, start_looking};
use crate::bundles::{all_good, form};
use crate::cleaning::{clean, later};
use crate::folders::allow;

/// Says "A lease for the lighthouse".
const LETTER: &str = include_str!("../../../helper/tests/files/letter.pdf");

/// No browser shows it, so it has a large picture too.
const PHOTO: &[u8] = include_bytes!("../../../helper/tests/files/phone.heic");

struct Lit {
    ida: Browser,
    db: Db,
    top: String,
    drive: String,
    looking: Looking,
    cache: PathBuf,
    running: JoinHandle<()>,
}

fn open(cache: &Path) -> Looking {
    Looking::new(Cache::new(cache.into(), 0), Some(Helper::find().unwrap()))
}

async fn lit() -> Lit {
    let cache = std::env::temp_dir().join(key::new().unwrap());
    lit_with(cache.clone(), open(&cache)).await
}

async fn lit_with(cache: PathBuf, looking: Looking) -> Lit {
    let db = testing::ready().await;
    let raff = start_looking(&db, &Sso::default(), Scanning(None), looking.clone()).await;
    let ida = person(&db, "ida").await;
    let mut ida = Browser::logged_in(&raff, &db, ida).await;
    let top = ida.top().await;
    let drive = testing::ids(&db, "select id from drives").await[0].to_string();
    let running = tokio::spawn(looking.clone().run(db.clone(), disk()));
    Lit { ida, db, top, drive, looking, cache, running }
}

impl Drop for Lit {
    fn drop(&mut self) {
        self.running.abort();
        let _ = fs::remove_dir_all(&self.cache);
    }
}

impl Lit {
    async fn until(&self, nothing: &'static str) {
        let wait = async {
            while testing::count(&self.db, nothing).await > 0 {
                sleep(Duration::from_millis(20)).await;
            }
        };
        assert!(timeout(Duration::from_secs(30), wait).await.is_ok(), "still: {nothing}");
    }

    async fn looked(&self) {
        self.until("select count(*) from contents where looked is null").await;
    }

    async fn found(&self, words: &str) -> usize {
        let drives = std::slice::from_ref(&self.drive);
        let wanted = Wanted { words, drives, most: 10, ..Wanted::default() };
        self.looking.search().unwrap().find(&wanted).await.unwrap().len()
    }

    async fn failed(&self) -> Vec<String> {
        let failed = "select name from nodes n join versions v on v.id = n.version_id
                      join contents c on c.id = v.content_id where c.looked = 'failed'";
        testing::texts(&self.db, failed).await
    }

    async fn item(&mut self, name: &str) -> Value {
        let (_, folder) = self.ida.get(&format!("/api/folders/{}", self.top)).await;
        folder["items"].as_array().unwrap().iter().find(|it| it["name"] == name).unwrap().clone()
    }

    fn pictures(&self) -> usize {
        let folders = fs::read_dir(self.cache.join("pictures")).unwrap();
        folders.map(|folder| fs::read_dir(folder.unwrap().path()).unwrap().count()).sum()
    }
}

impl Browser {
    async fn upload_bytes(&mut self, folder: &str, name: &str, bytes: &[u8]) {
        let list = json!([{ "path": name, "ifExists": "newVersion" }]);
        let form = form(&list, &["HERE"]);
        let (before, after) = form.split_once("HERE").unwrap();
        let form = [before.as_bytes(), bytes, after.as_bytes()].concat();
        assert_eq!(self.bundle(folder, form).await.0, StatusCode::OK);
    }

    async fn throw_away(&mut self, item: &Value) {
        let path = format!("/api/items/{}", item["id"].as_str().unwrap());
        assert!(self.send("DELETE", &path, Value::Null).await.0.is_success());
    }

    async fn picture(&mut self, item: &Value, more: &str) -> (StatusCode, HeaderMap, Bytes) {
        self.picture_at("/api", item, more).await
    }

    async fn picture_at(
        &mut self,
        at: &str,
        item: &Value,
        more: &str,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let (id, version) = (item["id"].as_str().unwrap(), item["version"].as_str().unwrap());
        let path = format!("{at}/files/{id}/picture?version={version}{more}");
        self.ask("GET", &path, &[], Body::empty()).await
    }
}

#[tokio::test]
async fn new_files_are_looked_at_by_themselves() {
    let mut lit = lit().await;
    let files = [
        ("letter.pdf", LETTER),
        ("note.txt", "buy milk for the lighthouse"),
        ("broken.pdf", "%PDF-1.4 and then nothing"),
        ("empty.txt", ""),
    ];
    lit.ida.upload(&lit.top, &files).await;
    lit.ida.upload_bytes(&lit.top, "phone.heic", PHOTO).await;
    lit.looked().await;
    assert_eq!((lit.found("lighthouse").await, lit.found("milk").await), (2, 1));
    assert_eq!(lit.failed().await, ["broken.pdf"]);

    let (letter, photo) = (lit.item("letter.pdf").await, lit.item("phone.heic").await);
    let note = lit.item("note.txt").await;
    let has = |item: &Value| (item["hasSmall"] == true, item["hasLarge"] == true);
    assert_eq!(
        [has(&letter), has(&photo), has(&note)],
        [(true, false), (true, true), (false, false)]
    );

    let (status, headers, small) = lit.ida.picture(&photo, "").await;
    assert_eq!((status, &small[8..12]), (StatusCode::OK, &b"WEBP"[..]));
    assert_eq!(headers[header::CONTENT_TYPE], "image/webp");
    assert!(headers[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(lit.ida.picture(&photo, "&large=true").await.0, StatusCode::OK);
    lit.running.abort();
    assert_eq!(lit.ida.picture(&letter, "&large=true").await.0, StatusCode::NOT_FOUND);
    lit.looked().await; // it never had one, so nobody looks for it again
    all_good(&lit.db).await;
}

/// The search dies whenever it hears this word. All other files still get in.
#[tokio::test]
async fn one_bad_file_does_not_stop_the_others() {
    let folder = std::env::temp_dir().join(key::new().unwrap());
    fs::create_dir(&folder).unwrap();
    let real = std::env::current_exe().unwrap().ancestors().nth(2).unwrap().join("raff-helper");
    let program = folder.join("helper");
    let script = format!(
        "#!/bin/sh\nhelper={real:?}\n[ $1 = index ] || exec $helper \"$@\"\n\
         sed -u /poison/Q | $helper \"$@\"\n"
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let cache = Cache::new(folder.clone(), 0);
    let mut lit = lit_with(folder, Looking::new(cache, Some(Helper::at(program)))).await;
    let files =
        [("1.txt", "lighthouse 1"), ("bad.txt", "poison lighthouse"), ("3.txt", "lighthouse 3")];
    lit.ida.upload(&lit.top, &files).await;
    lit.looked().await;
    assert_eq!((lit.failed().await, lit.found("lighthouse").await), (vec!["bad.txt".into()], 2));
    lit.ida.upload(&lit.top, &[("4.txt", "lighthouse 4")]).await;
    lit.looked().await;
    assert_eq!(lit.found("lighthouse").await, 3);
}

/// Everybody who has the folder open loads it again when a picture is there. Not more often.
#[tokio::test]
async fn only_new_pictures_are_news() {
    let mut lit = lit().await;
    let news = "select count(*) from changes";
    lit.ida.upload(&lit.top, &[("letter.pdf", LETTER), ("a.txt", "lighthouse")]).await;
    lit.looked().await;
    assert_eq!(testing::count(&lit.db, news).await, 3, "two files, and one picture");
    testing::run(&lit.db, "update contents set looked = null").await;
    lit.looked().await;
    assert_eq!(testing::count(&lit.db, news).await, 3);

    fs::remove_dir_all(lit.cache.join("pictures")).unwrap();
    let letter = lit.item("letter.pdf").await;
    assert_eq!(lit.ida.picture(&letter, "").await.0, StatusCode::NOT_FOUND);
    lit.looked().await;
    assert_eq!(testing::count(&lit.db, news).await, 4);
}

#[tokio::test]
async fn many_files_at_once() {
    let mut lit = lit().await;
    let text = |n| format!("lighthouse {n} ").repeat(5000);
    let texts: Vec<_> = (0..300).map(|n| (format!("{n}.txt"), text(n))).collect();
    let files: Vec<_> = texts.iter().map(|(name, text)| (&**name, &**text)).collect();
    lit.ida.upload(&lit.top, &files).await;
    lit.looked().await;
    assert_eq!(lit.found("\"lighthouse 299\"").await, 1);
}

#[tokio::test]
async fn a_picture_is_as_private_as_its_file() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top, &[("letter.pdf", LETTER)]).await;
    lit.looked().await;
    let letter = lit.item("letter.pdf").await;
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.ida.raff(), &lit.db, leo).await;
    assert_eq!(leo.picture(&letter, "").await.0, StatusCode::NOT_FOUND);
    allow(&lit.db, "leo", letter["id"].as_str().unwrap(), 10).await;
    assert_eq!(leo.picture(&letter, "").await.0, StatusCode::OK);

    // A stranger with a link sees the newest one, and nothing older.
    owner(&lit.ida.raff()).await;
    let link = format!("/api/items/{}/link", letter["id"].as_str().unwrap());
    let (_, link) = lit.ida.send("PUT", &link, json!({})).await;
    let mut stranger = Browser::new(&lit.ida.raff());
    let key = link["address"].as_str().unwrap().split_once("/s#").unwrap().1;
    let (_, opened) = stranger.send("POST", "/api/links/open", json!({ "key": key })).await;
    let at = format!("/api/links/{}", opened["id"].as_str().unwrap());
    assert_eq!(stranger.picture_at(&at, &opened["item"], "").await.0, StatusCode::OK);
    lit.ida.upload(&lit.top, &[("letter.pdf", "something else")]).await;
    assert_eq!(lit.ida.picture(&letter, "").await.0, StatusCode::OK);
    assert_eq!(stranger.picture_at(&at, &letter, "").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn what_is_gone_leaves_nothing_behind() {
    let mut lit = lit().await;
    let saved = lit.ida.upload(&lit.top, &[("letter.pdf", LETTER), ("a.txt", "lighthouse")]).await;
    lit.looked().await;
    assert_eq!((lit.found("lighthouse").await, lit.pictures()), (2, 1));
    lit.ida.throw_away(&saved[0]).await;
    later(&lit.db).await;
    clean(&lit.db).await;
    lit.until("select count(*) from forgotten_contents").await;
    assert_eq!((lit.found("lighthouse").await, lit.pictures()), (1, 0));
}

#[tokio::test]
async fn whoever_deletes_the_cache_only_has_to_wait() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top, &[("letter.pdf", LETTER), ("a.txt", "lighthouse")]).await;
    lit.looked().await;

    // Only the pictures. Whoever asks for one brings it back.
    fs::remove_dir_all(lit.cache.join("pictures")).unwrap();
    let letter = lit.item("letter.pdf").await;
    assert_eq!(lit.ida.picture(&letter, "").await.0, StatusCode::NOT_FOUND);
    lit.looked().await;
    assert_eq!(lit.ida.picture(&letter, "").await.0, StatusCode::OK);

    // Everything, while Raff is not running.
    lit.running.abort();
    fs::remove_dir_all(&lit.cache).unwrap();
    lit.looking = open(&lit.cache);
    lit.running = tokio::spawn(lit.looking.clone().run(lit.db.clone(), disk()));
    let wait = async {
        while lit.found("lighthouse").await < 2 {
            sleep(Duration::from_millis(50)).await;
        }
    };
    assert!(timeout(Duration::from_secs(30), wait).await.is_ok());
    lit.looked().await;
    assert_eq!(lit.pictures(), 1);

    // And while it is running, with nothing to do.
    sleep(Duration::from_millis(1500)).await;
    fs::remove_dir_all(&lit.cache).unwrap();
    let wait = async {
        while lit.found("lighthouse").await < 2 {
            sleep(Duration::from_millis(50)).await;
        }
    };
    assert!(timeout(Duration::from_secs(30), wait).await.is_ok(), "nobody noticed");
}

/// The database is from a backup, and the search is from after that: then this file was gone.
#[tokio::test]
async fn after_a_restore_everything_is_read_again() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top, &[("a.txt", "lighthouse")]).await;
    lit.looked().await;
    let search = lit.looking.search().unwrap();
    let hash = testing::contents(&lit.db).await.remove(0).1;
    search.remove(&[key_of(&lit.drive, &hash)]).await.unwrap();
    search.save().await.unwrap();
    search.rest().await;
    assert_eq!(lit.found("lighthouse").await, 0);

    lit.running.abort();
    testing::run(
        &lit.db,
        "update settings set value = to_jsonb(split_part(value #>> '{}', '-', 1) || '-7-7')
         where name = 'words'",
    )
    .await;
    lit.running = tokio::spawn(lit.looking.clone().run(lit.db.clone(), disk()));
    let wait = async {
        while lit.found("lighthouse").await == 0 {
            sleep(Duration::from_millis(50)).await;
        }
    };
    assert!(timeout(Duration::from_secs(30), wait).await.is_ok());
}

#[tokio::test]
async fn the_same_bytes_in_two_drives() {
    let mut lit = lit().await;
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.ida.raff(), &lit.db, leo).await;
    let top = leo.top().await;
    let saved = leo.upload(&top, &[("same.pdf", LETTER)]).await;
    lit.ida.upload(&lit.top, &[("letter.pdf", LETTER)]).await;
    lit.looked().await;
    assert_eq!((lit.found("lighthouse").await, lit.pictures()), (1, 1));
    leo.throw_away(&saved[0]).await;
    later(&lit.db).await;
    clean(&lit.db).await;
    lit.until("select count(*) from forgotten_contents").await;
    assert_eq!((lit.found("lighthouse").await, lit.pictures()), (1, 1));
    let letter = lit.item("letter.pdf").await;
    assert_eq!(lit.ida.picture(&letter, "").await.0, StatusCode::OK);
}
