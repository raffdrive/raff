//! Finds files by what they are about, as the server does. Needs the model: `tests/models.sh`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

struct Helper {
    program: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Helper {
    fn start(folder: &Path) -> Self {
        let model = Path::new(env!("CARGO_BIN_EXE_raff-helper")).ancestors().nth(2).unwrap();
        let model = model.join("share/raff/meaning");
        assert!(model.exists(), "run tests/models.sh first");
        let mut program = Command::new(env!("CARGO_BIN_EXE_raff-helper"))
            .arg("mean")
            .args([&model, folder])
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

    fn add(&mut self, key: &str, drive: &str, pieces: &[&str]) {
        let pieces: Vec<_> =
            pieces.iter().enumerate().map(|(at, it)| json!({ "at": at, "text": it })).collect();
        self.add_at(key, drive, &json!(pieces));
    }

    fn add_at(&mut self, key: &str, drive: &str, pieces: &Value) {
        let about = self.ask(&json!({ "about": pieces }))["about"].take();
        self.ask(&json!({ "put": [{ "key": key, "drive": drive, "about": about }] }));
    }

    fn find(&mut self, wanted: Value) -> Vec<(String, u64)> {
        let mut find = json!({ "drives": ["mine"], "most": 10, "least": 0.3 });
        find.as_object_mut().unwrap().extend(wanted.as_object().unwrap().clone());
        let found = self.ask(&json!({ "find": find }))["found"].take();
        let found = found.as_array().unwrap().iter();
        found.map(|it| (it["key"].as_str().unwrap().into(), it["at"].as_u64().unwrap())).collect()
    }

    fn about(&mut self, text: &str) -> Vec<(String, u64)> {
        self.find(json!({ "about": { "text": text } }))
    }

    /// Ends it like the server does when it stops.
    fn end(mut self) {
        self.to = None;
        assert!(self.program.wait().unwrap().success());
    }
}

const SOUP: &str =
    "Mercimek çorbası. Soğanı tereyağında kavurun, kırmızı mercimeği ve havucu ekleyin.";
const LEASE: &str = "Mietvertrag. Vermietet wird die Wohnung im 2. Stock, drei Zimmer, Küche und Bad. \
    Die monatliche Miete beträgt 780 Euro, die Kaution drei Monatsmieten.";
const LEASE_EN: &str = "Lease agreement. The landlord lets to the tenant the flat at 14 Park Road. \
    The rent of 950 pounds is due on the first day of each month. A deposit is held.";

fn some_files() -> (TempDir, Helper) {
    let folder = tempfile::tempdir().unwrap();
    let mut helper = Helper::start(folder.path());
    helper.add("soup", "mine", &[SOUP]);
    helper.add("lease", "mine", &["Seite 1 von 2.", LEASE]);
    helper.add("theirs", "theirs", &[LEASE_EN]);
    (folder, helper)
}

fn one(key: &str, at: u64) -> Vec<(String, u64)> {
    vec![(key.into(), at)]
}

#[test]
fn other_words_and_other_languages_find_it() {
    let (_folder, mut helper) = some_files();
    assert_eq!(helper.about("rental contract"), one("lease", 1));
    assert_eq!(helper.about("عقد إيجار الشقة"), one("lease", 1));
    assert_eq!(helper.about("lentil soup"), one("soup", 0));
    assert_eq!(helper.about("chess openings"), []);
    assert_eq!(helper.about(" \n"), []);
    let wanted = json!({ "about": { "text": "rental contract" }, "drives": ["mine", "theirs"] });
    assert_eq!(helper.find(wanted).len(), 2);
    let only = json!({ "about": { "text": "rental contract" }, "drives": [], "only": ["theirs"] });
    assert_eq!(helper.find(only), one("theirs", 0));
    let like = json!({ "about": { "file": "theirs" }, "least": 0.3 });
    assert_eq!(helper.find(like), one("lease", 1));
    assert_eq!(helper.find(json!({ "about": { "file": "nothing" } })), []);
    helper.end();
}

#[test]
fn it_survives_and_forgets() {
    let (folder, mut helper) = some_files();
    let name = helper.ask(&json!("name"))["kept"]["name"].take();
    let pieces = json!([
        { "at": 0, "text": "The weather in April" },
        { "at": 900, "text": "How to change the wheel of a bicycle" }
    ]);
    helper.add_at("soup", "mine", &pieces);
    helper.ask(&json!({ "remove": { "keys": ["lease"] } }));
    helper.end();

    let mut helper = Helper::start(folder.path());
    assert_eq!(helper.ask(&json!("name"))["kept"]["name"].take(), name);
    assert_eq!(helper.about("lentil soup"), []);
    assert_eq!(helper.about("rental contract"), []);
    assert_eq!(helper.about("Fahrrad reparieren"), one("soup", 900));
    helper.end();

    std::fs::remove_file(folder.path().join("meta.json")).unwrap();
    let mut helper = Helper::start(folder.path());
    assert_ne!(helper.ask(&json!("name"))["kept"]["name"].take(), name);
    assert_eq!(helper.about("Fahrrad reparieren"), []);
    helper.end();
}

/// The model is only read from the disk, and most of it stays there.
#[test]
fn it_needs_little_memory() {
    let (_folder, mut helper) = some_files();
    helper.about("rental contract");
    let status = std::fs::read_to_string(format!("/proc/{}/status", helper.program.id())).unwrap();
    let line = status.lines().find(|line| line.starts_with("RssAnon:")).unwrap();
    let kilobytes: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    assert!(kilobytes < 120_000, "{line}");
    println!("{line}");
}

/// With one thread, a small server needs a night for a thousand long texts. All of them let everybody
/// else go first.
#[test]
fn it_learns_with_several_cores() {
    let (_folder, helper) = some_files();
    let threads = std::fs::read_dir(format!("/proc/{}/task", helper.program.id())).unwrap();
    let nice = threads.map(|it| {
        let about = std::fs::read_to_string(it.unwrap().path().join("stat")).unwrap();
        about.rsplit(") ").next().unwrap().split(' ').nth(16).unwrap().to_owned()
    });
    let cores = std::thread::available_parallelism().unwrap().get();
    assert_eq!(nice.filter(|it| it == "10").count(), (cores / 2).clamp(1, 4));
    helper.end();
}
