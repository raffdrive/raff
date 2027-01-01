//! Looking inside files: their words can be found, and there are small pictures of them.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axkit::axum::Router;
use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::{HeaderMap, StatusCode, header};
use raff_api::env::Sso;
use raff_api::learning;
use raff_api::looking::Looking;
use raff_api::scanning::Scanning;
use raff_core::cache::Cache;
use raff_core::helper::{Helper, Models};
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
pub const PHOTO: &[u8] = include_bytes!("../../../helper/tests/files/phone.heic");

pub struct Lit {
    pub raff: Router,
    pub ida: Browser,
    pub db: Db,
    pub top: String,
    drive: String,
    pub looking: Looking,
    cache: PathBuf,
    running: JoinHandle<()>,
}

fn open(cache: &Path) -> Looking {
    Looking::new(Cache::new(cache.into(), 0), Some(Helper::find().unwrap()), Models::default())
}

pub async fn lit() -> Lit {
    let cache = std::env::temp_dir().join(key::new().unwrap());
    lit_with(cache.clone(), open(&cache)).await
}

/// The same, and it also learns what the files are about.
pub async fn learned() -> (Lit, JoinHandle<()>) {
    let cache = std::env::temp_dir().join(key::new().unwrap());
    let helper = Helper::find().unwrap();
    let models = helper.models();
    assert!(models.meaning.is_some() && models.letters.is_some(), "run tests/models.sh first");
    let looking = Looking::new(Cache::new(cache.clone(), 0), Some(helper), models);
    let lit = lit_with(cache, looking.clone()).await;
    let learning = tokio::spawn(learning::run(looking, lit.db.clone()));
    (lit, learning)
}

async fn lit_with(cache: PathBuf, looking: Looking) -> Lit {
    let db = testing::ready().await;
    let raff = start_looking(&db, &Sso::default(), Scanning::with(None), looking.clone()).await;
    let ida = person(&db, "ida").await;
    let mut ida = Browser::logged_in(&raff, &db, ida).await;
    let top = ida.top().await;
    let drive = testing::ids(&db, "select id from drives").await[0].to_string();
    let running = tokio::spawn(looking.clone().run(db.clone(), disk()));
    Lit { raff, ida, db, top, drive, looking, cache, running }
}

impl Drop for Lit {
    fn drop(&mut self) {
        self.running.abort();
        let _ = fs::remove_dir_all(&self.cache);
    }
}

impl Lit {
    pub async fn until(&self, nothing: &'static str) {
        let wait = async {
            while testing::count(&self.db, nothing).await > 0 {
                sleep(Duration::from_millis(20)).await;
            }
        };
        assert!(timeout(Duration::from_secs(30), wait).await.is_ok(), "still: {nothing}");
    }

    pub async fn looked(&self) {
        self.until("select count(*) from contents where looked is null").await;
    }

    pub async fn learned(&self) {
        self.until("select count(*) from contents where looked is null or not is_learned").await;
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

    pub async fn item(&mut self, name: &str) -> Value {
        let (_, folder) = self.ida.get(&format!("/api/folders/{}", self.top)).await;
        folder["items"].as_array().unwrap().iter().find(|it| it["name"] == name).unwrap().clone()
    }

    /// Raff starts again with the same database and files, and nothing else.
    pub async fn lose_the_cache(&mut self) {
        self.running.abort();
        self.looking.search().unwrap().rest().await;
        self.looking.meanings().unwrap().rest(Duration::ZERO).await;
        fs::remove_dir_all(&self.cache).unwrap();
        fs::create_dir_all(self.cache.join("pictures")).unwrap();
        self.running = tokio::spawn(self.looking.clone().run(self.db.clone(), disk()));
    }

    pub fn pictures(&self) -> usize {
        let folders = fs::read_dir(self.cache.join("pictures")).unwrap();
        folders.map(|folder| fs::read_dir(folder.unwrap().path()).unwrap().count()).sum()
    }
}

impl Browser {
    pub async fn upload_bytes(&mut self, folder: &str, name: &str, bytes: &[u8]) {
        let list = json!([{ "path": name, "ifExists": "newVersion" }]);
        let form = form(&list, &["HERE"]);
        let (before, after) = form.split_once("HERE").unwrap();
        let form = [before.as_bytes(), bytes, after.as_bytes()].concat();
        assert_eq!(self.bundle(folder, form).await.0, StatusCode::OK);
    }

    pub async fn throw_away(&mut self, item: &Value) {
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
    assert_eq!(headers[header::VARY], "cookie", "the next person in this browser asks again");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(lit.ida.picture(&photo, "&large=true").await.0, StatusCode::OK);
    lit.running.abort();
    assert_eq!(lit.ida.picture(&letter, "&large=true").await.0, StatusCode::NOT_FOUND);
    lit.looked().await; // it never had one, so nobody looks for it again
    all_good(&lit.db).await;
}

#[tokio::test]
async fn a_name_can_say_anything() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top, &[("letter", LETTER), ("photo.jpg", "not found")]).await;
    lit.ida.upload_bytes(&lit.top, "phone", PHOTO).await;
    lit.looked().await;
    for (name, kind) in [("letter", "pdf"), ("photo.jpg", "text"), ("phone", "picture")] {
        assert_eq!(lit.item(name).await["fileKind"], kind, "{name}");
    }

    // Without an ending, only this says what it is, so that is news too.
    let news = testing::count(&lit.db, "select count(*) from changes").await;
    lit.ida.upload(&lit.top, &[("Makefile", "all:"), ("notes.txt", "some"), (".env", "a")]).await;
    lit.looked().await;
    assert_eq!(testing::count(&lit.db, "select count(*) from changes").await, news + 3 + 2);
    let letter = lit.item("letter").await;
    lit.ida.throw_away(&letter).await;
    let (_, trash) = lit.ida.get(&format!("/api/drives/{}/trash", lit.drive)).await;
    assert_eq!(trash["items"][0]["fileKind"], "pdf", "{trash}");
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
    let mut lit =
        lit_with(folder, Looking::new(cache, Some(Helper::at(program)), Models::default())).await;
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

impl Browser {
    /// Which files have these words, and what is written around them.
    async fn with_words(&mut self, words: &str) -> Vec<(String, String)> {
        let words = words.replace(' ', "+");
        let (status, found) = self.get(&format!("/api/search/inside?text={words}")).await;
        assert_eq!((status, &found["unread"]), (StatusCode::OK, &json!(0)));
        let files = found["files"].as_array().unwrap().iter();
        let text = |file: &Value| {
            let pieces = file["text"].as_array().unwrap().iter().map(|text| text.as_str().unwrap());
            pieces
                .enumerate()
                .map(|(n, s)| if n % 2 == 1 { format!("[{s}]") } else { s.into() })
                .collect()
        };
        files.map(|file| (file["name"].as_str().unwrap().to_owned(), text(file))).collect()
    }
}

fn names(found: &[(String, String)]) -> Vec<&str> {
    found.iter().map(|(name, _)| &**name).collect()
}

#[tokio::test]
async fn the_search_shows_only_files_that_i_may_open() {
    let mut lit = lit().await;
    let files = [
        ("Trip/plan.txt", "We take the boat to the lighthouse, and the boat takes us back."),
        ("Trip/copy.txt", "We take the boat to the lighthouse, and the boat takes us back."),
        ("secret.txt", "The boat was never paid."),
        ("letter.pdf", LETTER),
        ("Caf\u{e9}.txt", "Caf\u{e9} au lait"),
    ];
    let saved = lit.ida.upload(&lit.top, &files).await;
    lit.looked().await;
    let ida = &mut lit.ida;
    let found = ida.with_words("boat light").await;
    let text = "We take the [boat] to the [lighthouse], and the [boat] takes us back.";
    assert_eq!(found[0].1, text);
    assert_eq!(names(&found).len(), 2, "both copies");
    assert_eq!(ida.with_words("boat").await.len(), 3);
    assert_eq!(names(&ida.with_words("lease").await), ["letter.pdf"]);
    let (_, lease) = ida.get("/api/search/inside?text=lease").await;
    assert_eq!(lease["files"][0]["page"], Value::Null, "it has only one");
    assert_eq!(names(&ida.with_words("CAFE").await), ["Caf\u{e9}.txt"]);
    for nothing in ["", "b", "+", "%00", "%22", "nowhere", "boat nowhere"] {
        assert_eq!(ida.with_words(nothing).await, []);
    }

    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &lit.db, leo).await;
    assert_eq!(leo.with_words("boat").await, []);
    let trip = testing::ids(&lit.db, "select id from nodes where name = 'Trip'").await[0];
    allow(&lit.db, "leo", &trip.to_string(), 10).await;
    assert_eq!(leo.with_words("boat").await.len(), 2);
    ida.throw_away(&saved[0]).await;
    assert_eq!(names(&leo.with_words("boat").await), ["copy.txt"]);

    // Only the newest text counts.
    ida.upload(&lit.top, &[("Trip/copy.txt", "We stay at home.")]).await;
    lit.looked().await;
    assert_eq!(leo.with_words("boat").await, []);
    assert_eq!(names(&leo.with_words("home").await), ["copy.txt"]);
}

/// Leo may open one small folder in a drive with very many files that fit better.
#[tokio::test]
async fn the_search_finds_the_few_among_many() {
    let mut lit = lit().await;
    let many: Vec<_> = (0..600).map(|n| (format!("{n}"), format!("boat {n}"))).collect();
    let mut files: Vec<_> = many.iter().map(|(name, text)| (&**name, &**text)).collect();
    let text = format!("boat {}", "and many other words ".repeat(50));
    files.push(("Few/plan.txt", &text));
    lit.ida.upload(&lit.top, &files).await;
    lit.looked().await;
    let leo = person(&lit.db, "leo").await;
    let mut leo = Browser::logged_in(&lit.ida.raff(), &lit.db, leo).await;
    let few = testing::ids(&lit.db, "select id from nodes where name = 'Few'").await[0];
    allow(&lit.db, "leo", &few.to_string(), 10).await;
    assert_eq!(names(&leo.with_words("boat").await), ["plan.txt"]);
    let ida = &mut lit.ida;
    assert_eq!(ida.with_words("boat").await.len(), 50);
    assert_eq!(names(&ida.with_words(&format!("boat&in={few}")).await), ["plan.txt"]);
    assert_eq!(names(&ida.with_words("baot&type=.txt").await), [""; 0]);
    assert_eq!(names(&ida.with_words("boat&type=.txt").await), ["plan.txt"]);
    assert_eq!(names(&ida.with_words("boat&type=picture").await), [""; 0]);
}

#[tokio::test]
async fn an_admin_sees_how_far_it_is() {
    let mut lit = lit().await;
    let mut sam = owner(&lit.ida.raff()).await;
    let task =
        |tasks: &Value| (tasks["looking"]["left"].clone(), tasks["looking"]["failed"].clone());
    lit.running.abort();
    let files = [("a.txt", "a"), ("bad.pdf", "%PDF-1.4"), ("the same.pdf", "%PDF-1.4")];
    let saved = lit.ida.upload(&lit.top, &files).await;
    let (_, tasks) = sam.get("/api/admin/tasks").await;
    assert_eq!(task(&tasks), (json!(2), json!(0)));
    assert_eq!(tasks["scanning"], Value::Null);

    lit.running = tokio::spawn(lit.looking.clone().run(lit.db.clone(), disk()));
    lit.looked().await;
    let (_, tasks) = sam.get("/api/admin/tasks").await;
    assert_eq!(task(&tasks), (json!(0), json!(1)));
    let (_, failed) = sam.get("/api/admin/tasks/failed").await;
    assert_eq!(failed.as_array().unwrap().len(), 1);
    assert_eq!((&failed[0]["name"], &failed[0]["drive"]), (&json!("bad.pdf"), &json!("ida")));
    assert_eq!(failed[0]["places"], 2);
    assert_eq!(failed[0]["why"], "It is damaged, or of a kind that we do not know.");

    let again = sam.send("POST", "/api/admin/tasks/failed", Value::Null).await;
    assert_eq!(again.0, StatusCode::NO_CONTENT);
    lit.looked().await;
    lit.ida.throw_away(&saved[1]).await;
    assert_eq!(sam.get("/api/admin/tasks/failed").await.1[0]["name"], "the same.pdf");
    lit.ida.throw_away(&saved[2]).await;
    assert_eq!(sam.get("/api/admin/tasks/failed").await.1, json!([]));
    assert_eq!(task(&sam.get("/api/admin/tasks").await.1), (json!(0), json!(0)));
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

/// A photo says when and where it was taken, but only to whoever may see it.
#[tokio::test]
async fn about_a_photo() {
    let mut lit = lit().await;
    let photo = include_bytes!("../../../helper/tests/files/place.jpg");
    lit.ida.upload_bytes(&lit.top.clone(), "Mecca.jpg", photo).await;
    lit.ida.upload(&lit.top.clone(), &[("words.jpg", "only words")]).await;
    let ask = async |browser: &mut Browser, item: &Value| {
        browser.get(&format!("/api/files/{}/about", item["id"].as_str().unwrap())).await
    };
    let (photo, words) = (lit.item("Mecca.jpg").await, lit.item("words.jpg").await);
    let (status, about) = ask(&mut lit.ida, &photo).await;
    assert_eq!((status, &about["camera"]), (StatusCode::OK, &json!("Google Pixel 9")));
    assert_eq!(about["place"]["town"]["name"], "Makkah");
    let (status, about) = ask(&mut lit.ida, &words).await;
    assert_eq!((status, &about["place"]), (StatusCode::OK, &Value::Null));
    let max = person(&lit.db, "max").await;
    let mut max = Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    assert_eq!(ask(&mut max, &photo).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_table_can_be_read() {
    let mut lit = lit().await;
    let top = lit.top.clone();
    lit.ida.upload(&top, &[("costs.csv", "What;Cost\nBoat;1,50\n"), ("words.md", "")]).await;
    let item = lit.item("costs.csv").await;
    let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap().to_owned());
    let path = format!("/api/files/{id}/table?version={version}");
    let (status, headers, table) = lit.ida.ask("GET", &path, &[], Body::empty()).await;
    assert_eq!(
        (status, &headers[header::CONTENT_ENCODING]),
        (StatusCode::OK, &"gzip".parse().unwrap())
    );
    assert_eq!(table[..2], [0x1f, 0x8b]);
    let words = lit.item("words.md").await;
    let [id, version] = ["id", "version"].map(|key| words[key].as_str().unwrap().to_owned());
    let other = format!("/api/files/{id}/table?version={}", item["version"].as_str().unwrap());
    let empty = format!("/api/files/{id}/table?version={version}&sheet=3");
    for (path, expected) in [(other, StatusCode::NOT_FOUND), (empty, StatusCode::OK)] {
        assert_eq!(lit.ida.ask("GET", &path, &[], Body::empty()).await.0, expected, "{path}");
    }
    // The second time it comes from the cache, and a short one is another one.
    assert_eq!(lit.ida.ask("GET", &path, &[], Body::empty()).await.2, table);
    let short = lit.ida.ask("GET", &format!("{path}&short=true"), &[], Body::empty()).await;
    assert_eq!((short.0, short.2), (StatusCode::OK, table));
    let max = person(&lit.db, "max").await;
    let mut max = Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    assert_eq!(max.ask("GET", &path, &[], Body::empty()).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn what_cannot_be_made_is_not_tried_again() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top.clone(), &[("broken.docx", "no letter")]).await;
    let item = lit.item("broken.docx").await;
    let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap().to_owned());
    let path = format!("/api/files/{id}/pdf?version={version}");
    assert_eq!(lit.ida.get(&path).await.0, StatusCode::NOT_FOUND);
    // The fastest of a few, because the computer may be busy.
    let mut fastest = Duration::MAX;
    for _ in 0..20 {
        let began = Instant::now();
        assert_eq!(lit.ida.get(&path).await.0, StatusCode::NOT_FOUND);
        fastest = fastest.min(began.elapsed());
    }
    assert!(fastest < Duration::from_millis(15), "nobody looked at it: {fastest:?}");
}

#[tokio::test]
async fn a_letter_has_a_picture_and_becomes_a_pdf() {
    const TRIP: &[u8] = include_bytes!("../../../helper/tests/files/trip.docx");
    let mut lit = lit().await;
    lit.ida.upload_bytes(&lit.top.clone(), "trip.docx", TRIP).await;
    lit.looked().await;
    let item = lit.item("trip.docx").await;
    assert_eq!((&item["hasSmall"], &item["fileKind"]), (&json!(true), &json!("doc")));
    let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap().to_owned());
    let path = format!("/api/files/{id}/pdf?version={version}");
    let (status, headers, pdf) = lit.ida.ask("GET", &path, &[], Body::empty()).await;
    assert_eq!(
        (status, &headers[header::CONTENT_TYPE]),
        (StatusCode::OK, &"application/pdf".parse().unwrap())
    );
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(lit.ida.ask("GET", &path, &[], Body::empty()).await.2, pdf, "it is kept");
    let needless = [("raff-password", "open")];
    let (_, headers, same) = lit.ida.ask("GET", &path, &needless, Body::empty()).await;
    assert_eq!(same, pdf);
    assert_ne!(headers[header::CACHE_CONTROL], "no-store", "nobody made it again");
    let max = person(&lit.db, "max").await;
    let mut max = Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    assert_eq!(max.ask("GET", &path, &[], Body::empty()).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_file_with_a_password() {
    const LETTER: &[u8] = include_bytes!("../../../helper/tests/files/locked/locked.odt");
    const TABLE: &[u8] = include_bytes!("../../../helper/tests/files/locked/locked.xlsx");
    let mut lit = lit().await;
    let top = lit.top.clone();
    lit.ida.upload_bytes(&top, "letter.odt", LETTER).await;
    lit.ida.upload_bytes(&top, "costs.xlsx", TABLE).await;
    for (name, job) in [("letter.odt", "pdf"), ("costs.xlsx", "table")] {
        let item = lit.item(name).await;
        let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap().to_owned());
        let path = format!("/api/files/{id}/{job}?version={version}");
        // "öffne مرحبا"
        let right = [("raff-password", "%C3%B6ffne%20%D9%85%D8%B1%D8%AD%D8%A8%D8%A7")];
        let wrong = [("raff-password", "open")];
        let strange = [("raff-password", "a%00b")];
        for other in [&[][..], &wrong, &strange, &[]] {
            let (status, _, _) = lit.ida.ask("GET", &path, other, Body::empty()).await;
            assert_eq!(status, StatusCode::LOCKED, "{name}, {other:?}");
        }
        let (status, headers, _) = lit.ida.ask("GET", &path, &right, Body::empty()).await;
        assert_eq!(
            (status, &headers[header::CACHE_CONTROL]),
            (StatusCode::OK, &"no-store".parse().unwrap())
        );
        let (status, _, _) = lit.ida.ask("GET", &path, &[], Body::empty()).await;
        assert_eq!(status, StatusCode::LOCKED, "nobody kept it");
    }
}
