//! Reads what is written in pictures. Needs the models: `tests/models.sh`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::io::{Cursor, Seek, Write};
use std::path::Path;
use std::process::Command;

use image::{DynamicImage, ImageFormat, RgbImage, imageops};

const NOTE: &[u8] = include_bytes!("files/note.png");

/// The words, and whether all went well.
fn scan(bytes: &[u8]) -> (String, bool) {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file.rewind().unwrap();
    scan_file(file)
}

fn scan_file(file: File) -> (String, bool) {
    let program = env!("CARGO_BIN_EXE_raff-helper");
    let models = Path::new(program).ancestors().nth(2).unwrap().join("share/raff/letters");
    assert!(models.exists(), "run tests/models.sh first");
    let mut helper = Command::new(program);
    let path = std::env::var("PATH").unwrap(); // where ffmpeg is
    helper.args(["scan", "600", models.to_str().unwrap()]).env_clear().env("PATH", path);
    let answer = helper.stdin(file).output().unwrap().stdout;
    let mut rest = &answer[..];
    let (mut text, mut is_done) = (String::new(), false);
    while let [part, a, b, c, d, more @ ..] = rest {
        let (bytes, more) = more.split_at(u32::from_be_bytes([*a, *b, *c, *d]) as usize);
        match part {
            b't' => text = String::from_utf8(bytes.into()).unwrap(),
            b'.' => is_done = true,
            _ => {}
        }
        rest = more;
    }
    (text, is_done)
}

fn png(picture: RgbImage) -> Vec<u8> {
    let mut png = Cursor::new(Vec::new());
    DynamicImage::from(picture).write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

#[track_caller]
fn is_the_note(text: &str) {
    for words in [
        "Repair of the lighthouse lamp, 14 March 2026",
        "450 euro",
        "من السيد أحمد",
        "Ремонт маяка",
    ] {
        assert!(text.contains(words), "{words} is not in {text}");
    }
}

#[test]
fn letters_of_three_kinds_whichever_way_the_page_lies() {
    let note = image::load_from_memory(NOTE).unwrap().into_rgb8();
    is_the_note(&scan(NOTE).0);
    is_the_note(&scan(&png(imageops::rotate90(&note))).0);
    is_the_note(&scan(&png(imageops::rotate180(&note))).0);
    is_the_note(&scan(&png(imageops::rotate270(&note))).0);
}

#[test]
fn a_scanned_pdf_has_pages() {
    let (text, is_done) = scan(include_bytes!("files/scan.pdf"));
    let pages: Vec<_> = text.split('\u{c}').collect();
    assert!(is_done && pages.len() == 2, "{text}");
    assert!(pages[0].starts_with("Receipt") && pages[1].contains("warranty of five years"));
}

#[test]
fn nothing_is_written_there() {
    let sky = RgbImage::from_fn(900, 600, |x, y| {
        let light = (x / 9 + y / 5) as u8;
        image::Rgb([light / 2, light, 255 - light / 3])
    });
    assert_eq!(scan(&png(sky)), (String::new(), true));
    assert_eq!(scan(&png(RgbImage::new(1, 1))), (String::new(), true));
    assert_eq!(scan(&png(RgbImage::new(3000, 2))), (String::new(), true));
    assert_eq!(scan(b"only a text"), (String::new(), true));
    assert_eq!(scan(b"%PDF-1.4"), (String::new(), false));
    assert_eq!(scan(&NOTE[..900]).0, "");
}
