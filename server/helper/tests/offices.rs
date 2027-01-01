//! Documents of Office as a PDF, from the real program.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::io::{Cursor, Seek, Write};
use std::path::PathBuf;
use std::process::Command;

use msoffice_crypto::encrypt_ooxml;
use pdf_oxide::PdfDocument;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Nothing if it did not end well.
fn made(job: &str, file: File) -> Option<Vec<u8>> {
    opened(&[job, "800"], file, None).ok()
}

/// How it ended if it did not end well.
fn opened(job: &[&str], file: File, password: Option<&str>) -> Result<Vec<u8>, Option<i32>> {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    let helper = helper.args(job).stdin(file).env_clear();
    let answer = helper.envs(password.map(|it| ("PASSWORD", it))).output().unwrap();
    if answer.status.success() { Ok(answer.stdout) } else { Err(answer.status.code()) }
}

fn file(bytes: &[u8]) -> File {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file.rewind().unwrap();
    file
}

fn sample(name: &str) -> File {
    File::open(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(name)).unwrap()
}

#[test]
fn letters_and_slides_have_their_pages() {
    for (name, pages, words) in [
        ("trip.docx", 2, ["Summer trip", "Lighthouse"]),
        ("trip.pptx", 2, ["Summer trip", "Friday at nine"]),
        ("trip.odt", 2, ["Summer trip", "Lighthouse"]),
        ("trip.rtf", 2, ["Summer trip", "Lighthouse"]),
        ("trip.odp", 2, ["Summer trip", "Friday at nine"]),
    ] {
        let pdf = made("pdf", sample(name)).unwrap();
        let pdf = PdfDocument::from_bytes(pdf).unwrap();
        assert_eq!(pdf.page_count().unwrap(), pages, "{name}");
        let text = pdf.extract_text(0).unwrap();
        assert!(words.iter().all(|word| text.contains(word)), "{name}: {text}");
    }
}

#[test]
fn the_first_page_as_a_small_picture() {
    for name in [
        "trip.docx",
        "trip.pptx",
        "../../../../web/tests/files/costs.xlsx",
        "trip.doc",
        "old.xls",
        "trip.odt",
        "trip.odp",
        "trip.rtf",
    ] {
        let small = made("cover", sample(name)).unwrap();
        assert!(small.starts_with(b"s") && small.get(5..9) == Some(b"RIFF"), "{name}");
    }
}

/// A drawing of LibreOffice, with the picture that it puts into everything.
#[test]
fn the_picture_that_libre_office_made() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]),
        ("Thumbnails/thumbnail.png", include_bytes!("files/note.png")),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let drawing = zip.finish().unwrap().into_inner();
    assert!(made("cover", file(&drawing)).unwrap().starts_with(b"s"));
    assert_eq!(made("pdf", file(&drawing)), None);
}

#[test]
fn everything_else_is_nothing() {
    // A table has a better way to be seen.
    assert_eq!(made("pdf", sample("old.xls")), None);
    assert_eq!(made("pdf", sample("letter.pdf")), None);
    assert_eq!(made("cover", file(b"PK\x03\x04 and nothing")), None);
}

#[test]
fn a_file_with_a_password() {
    const PASSWORD: &str = "öffne مرحبا";
    let pdf = &["pdf", "800"][..];
    let table = &["table", "400", "0", "100"][..];
    for (ending, job) in [
        ("docx", pdf),
        ("doc", pdf),
        ("pptx", pdf),
        ("odt", pdf),
        ("odp", pdf),
        ("xlsx", table),
        ("xls", table),
        ("ods", table),
    ] {
        let locked = || sample(&format!("locked/locked.{ending}"));
        assert_eq!(opened(job, locked(), None), Err(Some(3)), "{ending}");
        assert_eq!(opened(job, locked(), Some("open")), Err(Some(3)), "{ending}");
        assert!(opened(job, locked(), Some(PASSWORD)).is_ok(), "{ending}");
    }
}

/// Excel does this if a table is only protected from changes, and nobody knows that it has one.
#[test]
fn a_password_that_nobody_chose() {
    let trip = std::fs::read("tests/files/trip.docx").unwrap();
    let locked = encrypt_ooxml(&trip, "VelvetSweatshop").unwrap();
    assert!(made("pdf", file(&locked)).is_some());
}

/// Every one of them is cut off or changed somewhere. Nothing hangs, and nothing is told as a password.
#[test]
fn damaged_ones_are_nothing() {
    for name in ["trip.odt", "trip.odp", "trip.rtf", "locked/locked.odt", "locked/locked.docx"] {
        let bytes = std::fs::read(format!("tests/files/{name}")).unwrap();
        for part in 1..8 {
            let at = bytes.len() * part / 8;
            let _ = opened(&["pdf", "800"], file(&bytes[..at]), Some("open"));
            let mut other = bytes.clone();
            other[at..(at + 40).min(bytes.len())].fill(0xff);
            let ended = opened(&["pdf", "800"], file(&other), None);
            assert!(!matches!(ended, Err(None)), "{name}: it was killed at {at}");
        }
    }
}
