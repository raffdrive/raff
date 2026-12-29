//! Keeps the words of a few files and looks for them, as the server does: with two programs.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

struct Helper {
    program: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Helper {
    fn start(job: &str, folder: &Path) -> Self {
        let mut program = Command::new(env!("CARGO_BIN_EXE_raff-helper"))
            .arg(job)
            .arg(folder)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let to = program.stdin.take();
        let from = BufReader::new(program.stdout.take().unwrap());
        Self { program, to, from }
    }

    fn ask(&mut self, question: &Value) -> Value {
        writeln!(self.to.as_ref().unwrap(), "{question}").unwrap();
        let mut answer = String::new();
        self.from.read_line(&mut answer).unwrap();
        serde_json::from_str(&answer).unwrap()
    }

    fn add(&mut self, key: &str, drive: &str, text: &str) {
        self.ask(&json!({ "add": { "key": key, "drive": drive, "text": text } }));
    }

    fn find(&mut self, words: &str) -> Value {
        self.find_in(words, &["mine"])
    }

    fn find_in(&mut self, words: &str, drives: &[&str]) -> Value {
        let find = json!({ "words": words, "drives": drives, "skip": 0, "most": 10 });
        self.ask(&json!({ "find": find }))["found"].take()
    }

    fn show(&mut self, words: &str, key: &str) -> Value {
        self.ask(&json!({ "show": { "words": words, "keys": [key] } }))["shown"][0]["text"].take()
    }

    /// Ends it like the server does when it stops.
    fn end(mut self) {
        self.to = None;
        assert!(self.program.wait().unwrap().success());
    }
}

fn some_files() -> (TempDir, Helper, Helper) {
    let folder = tempfile::tempdir().unwrap();
    let mut index = Helper::start("index", folder.path());
    index.add("lease", "mine", "The lease of the garden house ends in March. Rent is due monthly.");
    index.add(
        "notes",
        "mine",
        "Monthly notes. In March the house needs paint, in April the garden.",
    );
    index.add("ajar", "mine", "عقد الإيجار للبيت في شهر آذار");
    index.add("daigaku", "mine", "私は東京大学で勉強しています");
    index.add("secret", "theirs", "Their lease is much cheaper.");
    index.ask(&json!("save"));
    let find = Helper::start("find", folder.path());
    (folder, index, find)
}

#[test]
fn finds_all_words_in_my_drives() {
    let (_folder, _index, mut find) = some_files();
    assert_eq!(find.find("lease"), json!(["lease"]));
    assert_eq!(find.find_in("lease", &["mine", "theirs"]).as_array().unwrap().len(), 2);
    assert_eq!(find.find_in("lease", &[]), json!([]));
    for both in ["march garden", "GARD"] {
        let mut found: Vec<_> =
            find.find(both).as_array().unwrap().iter().map(Value::to_string).collect();
        found.sort();
        assert_eq!(found, [r#""lease""#, r#""notes""#], "{both}");
    }
    assert_eq!(find.find("ارض ايجار"), json!([]));
    assert_eq!(find.find("إيجار"), json!(["ajar"]));
    assert_eq!(find.find("東京"), json!(["daigaku"]));
    assert_eq!(find.find("京東"), json!([])); // the other way round is another word
    assert_eq!(find.find(" ?! "), json!([]));
    let mut only = |keys: Value| {
        let find_it = json!({ "words": "house", "drives": [], "only": keys, "skip": 0, "most": 9 });
        find.ask(&json!({ "find": find_it }))["found"].take()
    };
    assert_eq!(only(json!(["notes", "secret", "gone"])), json!(["notes"]));
    assert_eq!(only(json!([])), json!([]));
}

#[test]
fn words_in_quotes_stand_side_by_side() {
    let (_folder, _index, mut find) = some_files();
    assert_eq!(find.find("\"garden house\""), json!(["lease"]));
    assert_eq!(find.find("\"garden hou\""), json!([]));
    assert_eq!(find.find("garden-hou"), json!(["lease"]));
}

#[test]
fn exactly_what_was_typed_goes_first() {
    let (_folder, mut index, mut find) = some_files();
    index.add("comment", "mine", "/** Access token expires at */");
    let other = r#""id_token": { "name": "id_token", "type": "text", "key": false }, "#;
    let columns = format!("{other}\n \"access_token_expires_at\": {{ }}, {}", other.repeat(9));
    index.add("columns", "mine", &columns);
    index.add("lines", "mine", "The token\n  expires at noon (or later). ".repeat(20).as_str());
    index.add("noon", "mine", "Noon, or later: the token expires - at last.");
    index.add("apart", "mine", "A house. And a garden.");
    index.ask(&json!("save"));

    let name = "access_token_expires_at";
    let exact = "\"access_token_expires_at\"";
    for (asked, mark) in [(name, name), (exact, name), ("ACCESS_token_exp", "access_token_expires")]
    {
        assert_eq!(find.find(asked), json!(["columns", "comment"]), "{asked}");
        // It shows this very place, and not another one with some of its words.
        let shown = find.show(asked, "columns");
        let marked: Vec<_> = shown.as_array().unwrap().iter().skip(1).step_by(2).collect();
        assert_eq!(marked, [mark], "{shown}");
    }
    assert_eq!(find.find("\"Access token expires at\""), json!(["comment", "columns"]));
    assert_eq!(find.find("\"token expires at\"")[0], "lines", "over two lines");
    assert_eq!(find.find("\"noon (or later)\""), json!(["lines", "noon"]));
    assert_eq!(find.find("\"noon, or later\""), json!(["noon", "lines"]));
    assert_eq!(find.find("garden house")[0], "lease", "side by side");

    // Also without quotes: what was typed comes before many of the same words.
    index.add("often", "mine", &"red {boat} from a red harbour, boat. ".repeat(30));
    index.add(
        "once",
        "mine",
        &format!("{} The red boat. {}", "word ".repeat(400), "word ".repeat(400)),
    );
    index.ask(&json!("save"));
    for half in ["red boat", "red bo", "Red  Boat"] {
        assert_eq!(find.find(half), json!(["once", "often"]), "{half}");
    }
    let shown = find.show("red boat", "once");
    assert_eq!(shown[1], "red boat", "{shown}");
    let mut from = |skip: u32| {
        let find_it = json!({ "words": name, "drives": ["mine"], "skip": skip, "most": 1 });
        find.ask(&json!({ "find": find_it }))["found"].take()
    };
    assert_eq!([from(0), from(1), from(2)], [json!(["columns"]), json!(["comment"]), json!([])]);
}

#[test]
fn one_typo_is_forgiven() {
    let (_folder, _index, mut find) = some_files();
    let mut typos = |words| {
        let find_it =
            json!({ "words": words, "drives": ["mine"], "skip": 0, "most": 9, "typos": true });
        find.ask(&json!({ "find": find_it }))["found"].take()
    };
    assert_eq!(typos("gardne paint"), json!(["notes"]));
    assert_eq!(typos("lxa"), json!([])); // too short to guess

    assert_eq!(find.find("gardne"), json!([])); // only if somebody asks for it
}

/// A log or a table can be very long, and many of them have the same words.
#[test]
fn many_long_texts_fit_into_its_memory() {
    let folder = tempfile::tempdir().unwrap();
    let mut index = Helper::start("index", folder.path());
    let long = format!("boat{}", " ".repeat(2 * 1024 * 1024 - 4));
    (0..110).for_each(|n| index.add(&n.to_string(), "mine", &long));
    index.ask(&json!("save"));
    let mut find = Helper::start("find", folder.path());
    let all = json!({ "words": "boat", "drives": ["mine"], "skip": 0, "most": 200 });
    let found = find.ask(&json!({ "find": all }))["found"].take();
    assert_eq!(found.as_array().unwrap().len(), 110);
    let shown = find.ask(&json!({ "show": { "words": "boat", "keys": found } }));
    assert_eq!(shown["shown"].as_array().unwrap().len(), 110);
}

/// Nobody makes all others wait with a whole book as a question.
#[test]
fn only_the_first_words_count() {
    let (_folder, _index, mut find) = some_files();
    let long = format!("{}cheese", "garden ".repeat(20));
    assert_eq!(find.find("garden cheese"), json!([]));
    assert_eq!(find.find(&long).as_array().unwrap().len(), 2);
    assert_eq!(find.find(&format!("\"{long}\"")), json!([]));
}

#[test]
fn shows_what_is_written_around_the_words() {
    let (_folder, mut index, mut find) = some_files();
    let shown = find.show("house gard", "lease");
    assert_eq!(
        shown,
        json!([
            "The lease of the ",
            "garden",
            " ",
            "house",
            " ends in March. Rent is due monthly."
        ])
    );
    assert_eq!(find.show("lease", "nothing"), json!([]));

    let long = format!("{} Zebra, at last. {}", "word ".repeat(500), "more ".repeat(500));
    index.add("long", "mine", &long);
    index.ask(&json!("save"));
    let shown = find.show("zebra", "long");
    let all = shown.as_array().unwrap();
    assert_eq!((all.len(), &all[1]), (3, &json!("Zebra")));
    assert!(all[0].as_str().unwrap().starts_with("…word"), "{shown}");
    assert!(all[2].as_str().unwrap().ends_with("more…"), "{shown}");
    let letters: usize = all.iter().map(|piece| piece.as_str().unwrap().chars().count()).sum();
    assert!((100..170).contains(&letters), "{letters}");

    // Three pages, and it is on the last one.
    index.add("book", "mine", "The sea\u{c}\u{c}and a whale");
    index.ask(&json!("save"));
    let shown = find.ask(&json!({ "show": { "words": "whale", "keys": ["book", "long"] } }));
    let book = json!({ "page": 3, "text": ["The sea  and a ", "whale", ""] });
    assert_eq!((&shown["shown"][0], &shown["shown"][1]["page"]), (&book, &Value::Null));
}

#[test]
fn a_file_is_replaced_and_removed() {
    let (_folder, mut index, mut find) = some_files();
    index.add("notes", "mine", "Nothing about paint any more, only cheese.");
    assert_eq!(find.find("april"), json!(["notes"])); // not saved yet
    index.ask(&json!({ "remove": { "keys": ["lease", "never there"] } }));
    index.ask(&json!("save"));
    assert_eq!(find.find("april"), json!([]));
    assert_eq!(find.find("cheese"), json!(["notes"]));
    assert_eq!(find.find("garden"), json!([]));
}

#[test]
fn a_new_one_waits_until_the_one_before_is_done() {
    let (folder, mut before, mut find) = some_files();
    let name = before.ask(&json!("name"));
    let mut index = Helper::start("index", folder.path());
    writeln!(index.to.as_ref().unwrap(), "\"name\"").unwrap();
    before.add("late", "mine", "The last one.");
    before.end();
    assert_eq!(index.ask(&json!("name")), name);
    index.add("later", "mine", "One more.");
    index.ask(&json!("save"));
    assert_eq!(find.find("last"), json!(["late"]));
}

/// What looks damaged can be a folder in which the one before still writes.
#[test]
fn nobody_deletes_anything_before_the_one_before_is_done() {
    let (folder, before, _find) = some_files();
    let meta = folder.path().join("meta.json");
    std::fs::rename(&meta, folder.path().join("away")).unwrap();
    let files = || std::fs::read_dir(folder.path()).unwrap().count();
    let there = files();
    let mut index = Helper::start("index", folder.path());
    sleep(Duration::from_millis(300));
    assert!(files() >= there && !meta.exists());
    before.end();
    index.ask(&json!("name"));
    assert!(meta.exists());
}

/// Whoever asks in the first moment is not told that something is broken.
#[test]
fn before_the_first_file_there_is_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let mut find = Helper::start("find", folder.path());
    assert_eq!((find.find("house"), find.show("house", "a")), (json!([]), json!([])));
    let mut index = Helper::start("index", folder.path());
    index.add("a", "mine", "A house.");
    index.ask(&json!("save"));
    assert_eq!(find.find("house"), json!(["a"]));
}

/// The name says whether it is still the same index.
#[test]
fn a_damaged_index_becomes_a_new_and_empty_one() {
    let (folder, mut index, find) = some_files();
    let name = index.ask(&json!("name"));
    index.end();
    find.end();
    let mut index = Helper::start("index", folder.path());
    assert_eq!(index.ask(&json!("name")), name);
    index.program.kill().unwrap();
    index.program.wait().unwrap();

    // Sometimes a disk loses one file, sometimes it has only half of it.
    let files = std::fs::read_dir(folder.path()).unwrap().map(|file| file.unwrap().path());
    let words = files.filter(|path| path.extension().is_some_and(|ending| ending == "term"));
    words.for_each(|path| std::fs::remove_file(path).unwrap());
    let mut index = Helper::start("index", folder.path());
    let second = index.ask(&json!("name"));
    assert_ne!(second, name);
    index.end();
    std::fs::write(folder.path().join("meta.json"), "{ half of").unwrap();
    let mut index = Helper::start("index", folder.path());
    assert_ne!(index.ask(&json!("name")), second);
    let mut find = Helper::start("find", folder.path());
    assert_eq!(find.find("house"), json!([]));
    index.add("again", "mine", "The house is back.");
    index.ask(&json!("save"));
    assert_eq!(find.find("house"), json!(["again"]));
}

/// Long texts can come faster than their words are kept, above all when the computer is busy.
#[test]
fn it_never_takes_more_than_it_can_carry() {
    let folder = tempfile::tempdir().unwrap();
    let mut index = Helper::start("index", folder.path());
    let long = "boat                                            ".repeat(200_000);
    (0..25).for_each(|n| index.add(&n.to_string(), "mine", &long));
    index.end();
}

#[test]
fn a_text_can_be_read_in_pieces() {
    let (_folder, mut index, mut find) = some_files();
    let pages = ["The first page is short.", &"Boats sail out. ".repeat(80)].join("\u{c}");
    index.add("pages", "mine", &pages);
    index.ask(&json!("save"));
    let cut = find.ask(&json!({ "cut": "pages" }))["cut"].take();
    assert_eq!(cut.as_array().unwrap().len(), 2, "{cut}");
    let at = cut[1]["at"].as_u64().unwrap();
    let begin = json!([["pages", 25], ["pages", at], ["lease", 4], ["gone", 9]]);
    let shown = find.ask(&json!({ "begin": begin }))["shown"].take();
    assert_eq!(shown[0]["page"], 2);
    assert!(shown[0]["text"][0].as_str().unwrap().starts_with("Boats sail out. Boats"), "{shown}");
    assert!(shown[0]["text"][0].as_str().unwrap().ends_with('…'));
    let lease = "lease of the garden house ends in March. Rent is due monthly.";
    assert_eq!(shown[2], json!({ "page": null, "text": [lease] }));
    assert_eq!(shown[3], json!({ "page": null, "text": [] }));
    assert_eq!(find.ask(&json!({ "cut": "gone" })), json!({ "cut": [] }));
}
