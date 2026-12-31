//! Documents of Office as a PDF, from the real program.
#![allow(clippy::unwrap_used, reason = "a test may fail")]

use std::fs::File;
use std::io::{Seek, Write};
use std::path::PathBuf;
use std::process::Command;

use pdf_oxide::PdfDocument;

/// Nothing if it did not end well.
fn made(job: &str, file: File) -> Option<Vec<u8>> {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    let answer = helper.args([job, "800"]).stdin(file).output().unwrap();
    answer.status.success().then_some(answer.stdout)
}

fn sample(name: &str) -> File {
    File::open(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(name)).unwrap()
}

#[test]
fn letters_and_slides_have_their_pages() {
    for (name, pages, words) in [
        ("trip.docx", 2, ["Summer trip", "Lighthouse"]),
        ("trip.pptx", 2, ["Summer trip", "Friday at nine"]),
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
    ] {
        let small = made("cover", sample(name)).unwrap();
        assert!(small.starts_with(b"s") && small.get(5..9) == Some(b"RIFF"), "{name}");
    }
}

#[test]
fn everything_else_is_nothing() {
    // A table has a better way to be seen.
    assert_eq!(made("pdf", sample("old.xls")), None);
    assert_eq!(made("pdf", sample("letter.pdf")), None);
    let mut broken = tempfile::tempfile().unwrap();
    broken.write_all(b"PK\x03\x04 and nothing").unwrap();
    broken.rewind().unwrap();
    assert_eq!(made("cover", broken), None);
}
