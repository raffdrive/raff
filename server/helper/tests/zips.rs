//! Looks into zips with the real program, as the server does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::io::{BufRead, Cursor, Read, Seek, Write};
use std::process::Command;

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

fn helper(zip: &[u8], words: &[&str]) -> Option<Vec<u8>> {
    let mut file: File = tempfile::tempfile().unwrap();
    file.write_all(zip).unwrap();
    file.rewind().unwrap();
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    let answer = helper.args(["zip", "200"]).args(words).env_clear().stdin(file).output().unwrap();
    answer.status.success().then_some(answer.stdout)
}

/// A name with a "/" at its end is a folder.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let day = DateTime::from_date_and_time(2024, 5, 6, 7, 8, 10).unwrap();
    let options = SimpleFileOptions::default().last_modified_time(day);
    for (name, bytes) in files {
        if name.ends_with('/') {
            zip.add_directory(*name, options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}

const TRIP: [(&str, &[u8]); 5] = [
    ("Trip/", b""),
    ("Trip/Day 1/boat.txt", b"a boat"),
    ("Trip/Day 1/deep/sea.txt", b"the sea"),
    ("Trip/empty/", b""),
    ("Trip/list.txt", b"bread"),
];

/// Name, ID and size of every line.
fn list(zip: &[u8], folder: &str) -> Vec<(String, String, u64)> {
    let answer: Value = serde_json::from_slice(&helper(zip, &["list", folder]).unwrap()).unwrap();
    assert_eq!(answer["isWhole"], true);
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let line = |it: &Value| (text(&it["name"]), text(&it["id"]), it["bytes"].as_u64().unwrap());
    answer["items"].as_array().unwrap().iter().map(line).collect()
}

/// The line before the bytes, and the bytes.
fn started(answer: &[u8]) -> (Value, &[u8]) {
    let end = answer.iter().position(|byte| *byte == b'\n').unwrap();
    (serde_json::from_slice(&answer[..end]).unwrap(), &answer[end + 1..])
}

/// A path, and what is in the file.
type Out = (String, Option<Vec<u8>>);

/// The path of everything that comes out, and what is in it. Nothing if it is broken.
fn all(zip: &[u8]) -> (Value, Vec<Out>) {
    let answer = helper(zip, &["all"]).unwrap();
    let (whole, mut rest) = started(&answer);
    let mut found = Vec::new();
    while !rest.is_empty() {
        let mut line = String::new();
        rest.read_line(&mut line).unwrap();
        let entry: Value = serde_json::from_str(&line).unwrap();
        let path: Vec<_> =
            entry["path"].as_array().unwrap().iter().map(|it| it.as_str().unwrap()).collect();
        let mut bytes = Vec::new();
        let is_file = ["isFolder", "isLocked", "isLink"].iter().all(|what| entry[what] == false);
        let next = |rest: &mut &[u8]| {
            let mut length = [0; 4];
            rest.read_exact(&mut length).unwrap();
            u32::from_be_bytes(length)
        };
        let mut length = if is_file { next(&mut rest) } else { 0 };
        while !matches!(length, 0 | u32::MAX) {
            let (piece, more) = rest.split_at(length as usize);
            bytes.extend_from_slice(piece);
            rest = more;
            length = next(&mut rest);
        }
        let is_good = length == 0;
        found.push((path.join("/"), is_good.then_some(bytes)));
    }
    (whole, found)
}

fn line(name: &str, id: &str, bytes: u64) -> (String, String, u64) {
    (name.into(), id.into(), bytes)
}

#[test]
fn it_looks_like_a_folder() {
    let trip = zip(&TRIP);
    assert_eq!(list(&trip, ""), [line("Trip", "Trip/", 18)]);
    let inside = [
        line("Day 1", "Trip/Day 1/", 13),
        line("empty", "Trip/empty/", 0),
        line("list.txt", "4", 5),
    ];
    assert_eq!(list(&trip, "Trip/"), inside);
    assert_eq!(list(&trip, "Trip/empty"), []);
    assert_eq!(helper(&trip, &["list", "Trip/other"]), None);
    let answer = helper(&trip, &["list", "Trip"]).unwrap();
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(answer["items"][2]["changedAt"], "2024-05-06T07:08:10Z");
    assert_eq!(list(&zip(&[]), ""), []);
    assert_eq!(helper(b"PK\x03\x04 is not enough", &["list", ""]), None);
}

#[test]
fn one_file_comes_out() {
    let trip = zip(&TRIP);
    let answer = helper(&trip, &["file", "2"]).unwrap();
    let (start, bytes) = started(&answer);
    assert_eq!(start, json!({ "name": "sea.txt", "bytes": 7, "isLocked": false }));
    assert_eq!(bytes, b"the sea");
    assert_eq!(helper(&trip, &["file", "0"]), None, "that is a folder");
    assert_eq!(helper(&trip, &["file", "9"]), None);
}

#[test]
fn some_of_it_is_a_new_zip() {
    let trip = zip(&TRIP);
    let names = |wanted: &[&str]| {
        let answer = helper(&trip, &[&["some"], wanted].concat()).unwrap();
        let (start, bytes) = started(&answer);
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut names = Vec::new();
        for at in 0..zip.len() {
            let mut file = zip.by_index(at).unwrap();
            std::io::copy(&mut file, &mut std::io::sink()).unwrap(); // it checks what comes out
            names.push(file.name().unwrap().into_owned());
        }
        (start["name"].as_str().unwrap().to_owned(), names)
    };
    let deep = ["Day 1/boat.txt", "Day 1/deep/sea.txt"].map(String::from).to_vec();
    assert_eq!(names(&["Trip/Day 1/"]), ("Day 1.zip".into(), deep));
    let both = ["empty/", "list.txt"].map(String::from).to_vec();
    assert_eq!(names(&["Trip/empty/", "4"]), ("Files.zip".into(), both));
}

#[test]
fn everything_comes_out() {
    let (whole, files) = all(&zip(&TRIP));
    assert_eq!(whole, json!({ "folder": "Trip", "bytes": 18 }));
    let file = |path: &str, text: &str| (path.to_owned(), Some(text.as_bytes().to_vec()));
    let wanted = [
        file("Day 1/boat.txt", "a boat"),
        file("Day 1/deep/sea.txt", "the sea"),
        file("empty", ""),
        file("list.txt", "bread"),
    ];
    assert_eq!(files, wanted);
    // Not everything is in one folder, or that is a file.
    assert_eq!(all(&zip(&[("a/b", b"1"), ("c", b"2")])).0["folder"], Value::Null);
    assert_eq!(all(&zip(&[("c", b"2")])).0["folder"], Value::Null);
    let long = vec![7; 200_000];
    assert_eq!(all(&zip(&[("long", &long)])).1, [("long".into(), Some(long))]);
}

#[test]
fn nothing_leads_out_of_it() {
    let evil = zip(&[("../../etc/passwd", b"1"), ("/abs//x", b"2"), ("a/./../b", b"3")]);
    let names: Vec<_> = all(&evil).1.into_iter().map(|(path, _)| path).collect();
    assert_eq!(names, ["etc/passwd", "abs/x", "a/b"]);
    // What a Mac adds is nothing that somebody put there.
    let mac = zip(&[("a.txt", b"1"), ("__MACOSX/._a.txt", b"2"), (".DS_Store", b"3")]);
    assert_eq!(list(&mac, ""), [line("a.txt", "0", 1)]);
}

#[test]
fn one_broken_file_says_nothing_about_the_others() {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for text in ["first", "second", "third"] {
        zip.start_file(text, options).unwrap();
        write!(zip, "the {text}").unwrap();
    }
    let mut zip = zip.finish().unwrap().into_inner();
    let at = zip.windows(10).position(|bytes| bytes == b"the second").unwrap();
    zip[at] = b'T';
    let good: Vec<_> = all(&zip).1.into_iter().map(|(_, bytes)| bytes.is_some()).collect();
    assert_eq!(good, [true, false, true]);
    // And nobody gets it as if it were good.
    assert!(helper(&zip, &["file", "0"]).is_some());
    assert_eq!(helper(&zip, &["file", "1"]), None);
}

#[test]
fn the_same_name_twice_gets_a_number() {
    let zip = zip(&[("day/x.txt", b"1"), ("day//x.txt", b"2")]);
    for (wanted, first) in [(&["some", "day/"][..], "day/x"), (&["some", "0", "1"], "x")] {
        let answer = helper(&zip, wanted).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(started(&answer).1)).unwrap();
        let names: Vec<_> =
            (0..2).map(|at| zip.by_index(at).unwrap().name().unwrap().into_owned()).collect();
        assert_eq!(names, [format!("{first}.txt"), format!("{first} (2).txt")]);
    }
}

/// Old programs write names in the alphabet of the computer, and say nothing about it.
#[test]
fn names_in_any_alphabet() {
    let name = "صور الرحلة الى البحر.txt";
    let (old, ..) = encoding_rs::WINDOWS_1256.encode(name);
    let plain = "x".repeat(old.len());
    let mut zip = zip(&[(&plain, b"1")]);
    while let Some(at) = zip.windows(old.len()).position(|bytes| bytes == plain.as_bytes()) {
        zip[at..at + old.len()].copy_from_slice(&old);
    }
    assert_eq!(list(&zip, ""), [line(name, "0", 1)]);
    let windows = self::zip(&[(r"Trip\boat.txt", b"1")]);
    assert_eq!(list(&windows, "Trip"), [line("boat.txt", "0", 1)]);
}
