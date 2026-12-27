//! Gives the real program one file, as the server does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::io::{Cursor, Seek, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// The parts of the answer: a letter and the bytes.
fn read(bytes: &[u8]) -> Vec<(char, Vec<u8>)> {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file.rewind().unwrap();
    let (parts, status) = read_file(file, 200);
    assert!(status.success(), "{status}");
    parts
}

fn read_file(file: File, megabytes: u32) -> (Vec<(char, Vec<u8>)>, std::process::ExitStatus) {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    helper.args(["read", &megabytes.to_string()]).env_clear().stdin(file);
    let answer = helper.output().unwrap();
    let mut rest = &answer.stdout[..];
    let mut parts = Vec::new();
    while let [part, a, b, c, d, more @ ..] = rest {
        let (bytes, more) = more.split_at(u32::from_be_bytes([*a, *b, *c, *d]) as usize);
        parts.push((*part as char, bytes.to_vec()));
        rest = more;
    }
    (parts, answer.status)
}

/// The words in it. The answer has to be a complete one.
fn words(bytes: &[u8]) -> String {
    let mut parts = read(bytes);
    assert_eq!(parts.pop(), Some(('.', vec![])));
    let text = parts.into_iter().find(|(part, _)| *part == 't');
    text.map(|(_, text)| String::from_utf8(text).unwrap()).unwrap_or_default()
}

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The smallest PDF with these letters on its page.
fn pdf(text: &str) -> Vec<u8> {
    let page = format!("BT /F1 24 Tf 20 100 Td ({text}) Tj ET");
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]/Contents 4 0 R\
         /Resources<</Font<</F1 5 0 R>>>>>>"
            .into(),
        format!("<</Length {}>>stream\n{page}\nendstream", page.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut places = String::new();
    for (number, object) in (1..).zip(&objects) {
        places += &format!("{:010} 00000 n \n", pdf.len());
        pdf += &format!("{number} 0 obj{object}endobj\n");
    }
    let table = pdf.len();
    pdf += &format!("xref\n0 6\n0000000000 65535 f \n{places}");
    pdf += &format!("trailer<</Size 6/Root 1 0 R>>\nstartxref\n{table}\n%%EOF");
    pdf.into()
}

#[test]
fn plain_text_in_any_alphabet() {
    assert_eq!(words("Rent:\n\n  1200 €\tمرحبا".as_bytes()), "Rent: 1200 € مرحبا");
    let windows: Vec<u8> = "\u{feff}Größe".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(words(&windows), "Größe");
    // An old file from Windows, in Arabic: the letters have one byte each.
    let (old, ..) = encoding_rs::WINDOWS_1256.encode("السلام عليكم ورحمة الله وبركاته");
    assert_eq!(words(&old), "السلام عليكم ورحمة الله وبركاته");
}

#[test]
fn a_pdf() {
    assert_eq!(words(&pdf("Lease of the garden house")), "Lease of the garden house");
}

#[test]
fn documents_of_today() {
    let word = zip(&[
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/document.xml",
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Dear </w:t></w:r><w:r><w:t>landlord</w:t></w:r></w:p></w:body></w:document>"#,
        ),
    ]);
    assert_eq!(words(&word), "Dear landlord");
    let libre_office = zip(&[(
        "content.xml",
        r#"<o xmlns:text="t"><text:p>Bi<text:span>cyc</text:span>le &amp; b&#252;s</text:p><text:p>Two</text:p></o>"#,
    )]);
    assert_eq!(words(&libre_office), "Bicycle & büs Two");
    let book = zip(&[
        ("META-INF/container.xml", "<container/>"),
        ("one.xhtml", "<html><style>p { color: red }</style><p>Call me</p></html>"),
        ("two.html", "<p>Ishmael<br>twice</p>"),
    ]);
    assert_eq!(words(&book), "Call me Ishmael twice");
    assert_eq!(words(&zip(&[("holiday.txt", "a file of its own")])), "");
}

#[test]
fn a_very_long_text_keeps_its_beginning() {
    let text = words("word ".repeat(1_500_000).as_bytes());
    assert!(text.len() > 2_000_000 && text.len() <= 2 * 1024 * 1024, "{}", text.len());
    // Here only a part of it is read, and that ends in the middle of a letter.
    let text = words(format!("ab{}", "€ ".repeat(2_500_000)).as_bytes());
    assert!(text.ends_with("€ €"), "{:?}", text.chars().next_back());
}

/// From before 2007. Nobody says which of the three programs it is for.
#[test]
fn an_old_document() {
    // From the tests of Apache Tika, Apache License 2.0.
    let text = words(include_bytes!("files/old.xls"));
    assert_eq!(text, "Munka1 date 2018-09-20 1996-08-10");
}

/// The answer is always complete, only without words.
#[test]
fn broken_files_have_no_words() {
    let mut half = pdf("Half of it");
    half.truncate(120);
    let mut old = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    old.resize(3000, 7);
    for bytes in [&b""[..], &half, &old, b"PK\x03\x04 is no zip", b"\x7fELF\x02\x01\x01\x00"] {
        assert_eq!(words(bytes), "");
    }
}

/// Then the server knows: this file is too much for the helper.
#[test]
fn a_file_that_needs_too_much_kills_only_the_helper() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"%PDF-1.4\n").unwrap();
    file.set_len(90 * 1024 * 1024).unwrap();
    let (parts, status) = read_file(file, 50);
    assert!(parts.is_empty());
    assert!(status.signal().is_some(), "{status}");
}
