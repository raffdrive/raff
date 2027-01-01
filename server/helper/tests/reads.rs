//! Gives the real program one file, as the server does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::io::{Cursor, Seek, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

use image::{ImageFormat, Rgb, RgbImage};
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
    let path = std::env::var("PATH").unwrap(); // where ffmpeg is
    helper.args(["read", &megabytes.to_string()]).env_clear().env("PATH", path).stdin(file);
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

/// One part of a complete answer. If it comes twice, the last one counts.
fn part(bytes: &[u8], wanted: char) -> Option<Vec<u8>> {
    let mut parts = read(bytes);
    assert_eq!(parts.pop(), Some(('.', vec![])));
    parts.into_iter().rfind(|(part, _)| *part == wanted).map(|(_, bytes)| bytes)
}

/// The last word counts.
#[track_caller]
fn kind(bytes: &[u8]) -> String {
    let mut kinds = read(bytes).into_iter().filter(|(part, _)| *part == 'k');
    kinds.next_back().map(|(_, name)| String::from_utf8(name).unwrap()).unwrap_or_default()
}

fn words(bytes: &[u8]) -> String {
    part(bytes, 't').map(|text| String::from_utf8(text).unwrap()).unwrap_or_default()
}

/// The small and the large picture.
fn pictures(bytes: &[u8]) -> (Option<RgbImage>, Option<RgbImage>) {
    let picture = |wanted| {
        let webp = part(bytes, wanted)?;
        Some(image::load_from_memory_with_format(&webp, ImageFormat::WebP).unwrap().into_rgb8())
    };
    (picture('s'), picture('l'))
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
    pages(&[text])
}

fn pages(texts: &[&str]) -> Vec<u8> {
    // Two objects for each page come after the first three.
    let numbers = (0..texts.len()).map(|page| 4 + 2 * page);
    let kids: Vec<_> = numbers.clone().map(|number| format!("{number} 0 R")).collect();
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        format!("<</Type/Pages/Kids[{}]/Count {}>>", kids.join(" "), texts.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
    ];
    for (number, text) in numbers.zip(texts) {
        let page = format!("BT /F1 24 Tf 20 100 Td ({text}) Tj ET");
        objects.push(format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]/Contents {} 0 R\
             /Resources<</Font<</F1 3 0 R>>>>>>",
            number + 1
        ));
        objects.push(format!("<</Length {}>>stream\n{page}\nendstream", page.len()));
    }
    let mut pdf = String::from("%PDF-1.4\n");
    let mut places = String::new();
    for (number, object) in (1..).zip(&objects) {
        places += &format!("{:010} 00000 n \n", pdf.len());
        pdf += &format!("{number} 0 obj{object}endobj\n");
    }
    let (table, all) = (pdf.len(), objects.len() + 1);
    pdf += &format!("xref\n0 {all}\n0000000000 65535 f \n{places}");
    pdf += &format!("trailer<</Size {all}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF");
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
    assert_eq!(words(&pages(&["Lease of", "", "the house"])), "Lease of\u{c}\u{c}the house");
    assert_eq!(words(b"Lease\x0c of"), "Lease of", "only a PDF says where its pages are");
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
fn what_it_is_whatever_its_name_says() {
    let sheet = zip(&[("[Content_Types].xml", ""), ("xl/workbook.xml", "")]);
    let book = zip(&[("mimetype", ""), ("META-INF/container.xml", "")]);
    let files = [
        (pdf("Lease"), "pdf"),
        (sheet, "sheet"),
        (book, "doc"),
        (include_bytes!("files/old.xls").to_vec(), "sheet"),
        (zip(&[("holiday.txt", "")]), "zip"),
        (photo(60, 40), "picture"),
        (include_bytes!("files/phone.heic").to_vec(), "picture"),
        (ffmpeg("color=red:size=64x64:rate=5", &["-t", "1"], ".webm"), "video"),
        (ffmpeg("sine=duration=0.3", &[], ".mp3"), "sound"),
        (b"all: build".to_vec(), "text"),
        (b"\x7fELF\x02\x01\x01\x00 a program".to_vec(), ""),
    ];
    for (bytes, wanted) in files {
        assert_eq!(kind(&bytes), wanted);
    }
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

/// The old Excel file, but with another name on the part where the table is.
fn old_file_with(name: &str) -> Vec<u8> {
    let utf16 = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    let mut file = include_bytes!("files/old.xls").to_vec();
    let at = file.windows(16).position(|bytes| bytes == utf16("Workbook")).unwrap();
    file[at..at + 2 * name.len()].copy_from_slice(&utf16(name));
    file[at + 64] = u8::try_from(2 * name.len() + 2).unwrap(); // its length
    file
}

/// What is wrong with it, and nothing else.
fn trouble(bytes: &[u8]) -> String {
    let mut parts = read(bytes);
    parts.retain(|(part, _)| *part != 'k');
    assert_eq!(parts.len(), 1, "{parts:?}");
    let (part, why) = parts.remove(0);
    assert!(matches!(part, '!' | '?'), "{part}");
    String::from_utf8(why).unwrap()
}

#[test]
fn broken_files_say_so() {
    let mut half = pdf("Half of it");
    half.truncate(120);
    let mut old = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    old.resize(3000, 7);
    let film = b"\0\0\0\x18ftypisom, but nothing more";
    for bytes in [&half[..], &old, b"PK\x03\x04 is no zip", &photo(600, 400)[..300], film] {
        let trouble = trouble(bytes);
        assert!(
            trouble.starts_with("It is damaged, or of a kind that we do not know.\n"),
            "{trouble}"
        );
    }
    assert_eq!(trouble(&old_file_with("EncryptedPackage")), "It is locked with a password.");
    let mail = old_file_with("__properties");
    let no_icon = b"\0\0\x01\0\x38\x02, so 568 pictures?";
    for bytes in [&b""[..], b"\x7fELF\x02\x01\x01\x00 a program", no_icon, &mail] {
        assert_eq!(words(bytes), ""); // nothing wrong with these
    }
}

/// Then the server knows: this file is too much for the helper.
#[test]
fn a_file_that_needs_too_much_kills_only_the_helper() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"%PDF-1.4\n").unwrap();
    file.set_len(90 * 1024 * 1024).unwrap();
    let (parts, status) = read_file(file, 50);
    assert_eq!(parts, [('k', b"pdf".to_vec())]);
    assert!(status.signal().is_some(), "{status}");
}

/// A plan of a house has a hundred thousand lines on its first page.
#[test]
fn the_words_of_a_pdf_come_before_its_picture() {
    let lines = "10 20 30 40 50 60 c ".repeat(100_000);
    let plan = pdf(&format!("Floor plan) Tj ET 0 0 m {lines} S BT ("));
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&plan).unwrap();
    file.rewind().unwrap();
    let (parts, status) = read_file(file, 130);
    assert_eq!(parts[1], ('t', b"Floor plan".to_vec()));
    assert!(status.success() || status.signal().is_some(), "{status}");
}

/// Red on the left, blue on the right, and noise, so that it is as big as a photo.
fn photo(width: u32, height: u32) -> Vec<u8> {
    let half = format!("size={}x{height}", width / 2);
    let halves = format!("color=red:{half}[red];color=blue:{half}[blue]");
    let picture = format!("{halves};[red][blue]hstack,noise=alls=30,format=yuvj420p");
    ffmpeg(&picture, &["-frames:v", "1", "-q:v", "2"], ".jpg")
}

fn ffmpeg(picture: &str, how: &[&str], ending: &str) -> Vec<u8> {
    let file = tempfile::Builder::new().suffix(ending).tempfile().unwrap();
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-v", "error", "-y", "-f", "lavfi", "-i", picture]).args(how).arg(file.path());
    assert!(ffmpeg.status().unwrap().success());
    std::fs::read(file.path()).unwrap()
}

#[track_caller]
fn assert_like(picture: &RgbImage, (x, y): (u32, u32), wanted: [u8; 3]) {
    let Rgb(is) = picture.get_pixel(x, y);
    assert!(is.iter().zip(wanted).all(|(is, wanted)| is.abs_diff(wanted) < 40), "{is:?}");
}

const RED: [u8; 3] = [254, 10, 10];
const BLUE: [u8; 3] = [10, 10, 254];

#[test]
fn a_photo_gets_two_pictures() {
    // Very big ones go another way.
    for (width, height) in [(2400, 1600), (4200, 2800)] {
        let (small, large) = pictures(&photo(width, height));
        let (small, large) = (small.unwrap(), large.unwrap());
        assert_eq!((small.dimensions(), large.dimensions()), ((512, 341), (2048, 1365)));
        assert_like(&small, (50, 100), RED);
        assert_like(&small, (450, 100), BLUE);
    }
}

#[test]
fn a_photo_stands_as_the_phone_was_held() {
    let mut photo = photo(600, 400);
    // "Turn it a quarter to the right", in the words of cameras.
    let turn =
        b"\xff\xe1\0\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    photo.splice(2..2, *turn);
    let (small, large) = pictures(&photo);
    let small = small.unwrap();
    assert_eq!(small.dimensions(), (341, 512));
    assert_like(&small, (100, 50), RED);
    assert_like(&small, (100, 450), BLUE);
    assert_eq!(large, None); // the photo itself is quickly there
}

/// Its red is a stronger one than a usual screen has.
#[test]
fn a_photo_of_an_iphone() {
    let (small, large) = pictures(include_bytes!("files/phone.heic"));
    let small = small.unwrap();
    assert_eq!(small.dimensions(), (64, 96));
    assert_eq!(large.unwrap().dimensions(), (64, 96)); // browsers cannot show the photo itself
    assert!(small.get_pixel(20, 20)[0] > 250 && small.get_pixel(20, 80)[2] > 250);
}

#[test]
fn a_film() {
    // It has no tenth second, and the short one not even a first.
    for (seconds, codec) in [("0.2", "mpeg4"), ("2", "libx264")] {
        let film =
            ffmpeg("color=red:size=640x360:rate=10", &["-t", seconds, "-c:v", codec], ".mkv");
        let (small, large) = pictures(&film);
        assert_like(&small.unwrap(), (100, 100), RED);
        assert_eq!(large.unwrap().dimensions(), (640, 360));
    }
}

/// The films of newer phones are brighter than a usual screen can be. White paper in one is no grey.
#[test]
fn a_bright_film() {
    // 75% is how bright paper is.
    let paper = "color=0xBFBFBF:size=640x360:rate=10,format=yuv420p10le,\
                 setparams=color_trc=arib-std-b67:color_primaries=bt2020:colorspace=bt2020nc";
    let how = ["-t", "0.4", "-c:v", "libx265", "-x265-params", "log-level=error"];
    let film = ffmpeg(paper, &how, ".mov");
    let small = pictures(&film).0.unwrap();
    assert!(small.get_pixel(100, 100)[0] > 205, "{:?}", small.get_pixel(100, 100));
}

/// The pictures of a DVD are stored narrower than they are shown.
#[test]
fn a_wide_film() {
    let film = ffmpeg("color=red:size=320x240:rate=10,setsar=2", &["-t", "0.4"], ".mkv");
    assert_eq!(pictures(&film).1.unwrap().dimensions(), (640, 240));
}

#[test]
fn the_cover_of_a_song() {
    let sound = ["-f", "lavfi", "-i", "sine=duration=0.3", "-map", "0", "-map", "1"];
    let cover = ["-frames:v", "1", "-c:v", "mjpeg", "-disposition:v", "attached_pic"];
    let song = ffmpeg("color=red:size=300x300", &[&sound[..], &cover].concat(), ".mp3");
    let (small, _) = pictures(&song);
    assert_like(&small.unwrap(), (100, 100), RED);
    let silent = ffmpeg("sine=duration=0.3", &[], ".mp3");
    assert_eq!(pictures(&silent), (None, None)); // and nothing is wrong with it
}

#[test]
fn the_first_page_of_a_pdf() {
    let (small, _) = pictures(&pdf("Lease"));
    let small = small.unwrap();
    assert_eq!(small.dimensions(), (512, 341));
    assert_eq!(small.get_pixel(5, 5).0, [255, 255, 255]);
    assert!(small.pixels().any(|pixel| pixel[0] < 50), "no letters");
}

#[test]
fn a_letter_in_rtf() {
    let letter = br"{\rtf1\ansi Summer \b trip\b0\par It says %PDF-1.4}";
    assert_eq!(
        (kind(letter).as_str(), words(letter).as_str()),
        ("doc", "Summer trip It says %PDF-1.4")
    );
    // Without a word, the signs are not taken for words.
    assert_eq!(words(br"{\rtf1\ansi }"), "");
    // Too many lines for the library and this little memory. The words can be found anyway.
    let long = format!(r"{{\rtf1\ansi {}}}", r"lighthouse\par ".repeat(200_000));
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(long.as_bytes()).unwrap();
    file.rewind().unwrap();
    let (parts, status) = read_file(file, 60);
    assert!(!status.success());
    let words = parts.into_iter().rfind(|(part, _)| *part == 't').unwrap().1;
    assert!(String::from_utf8(words).unwrap().contains("lighthouse"));
}

/// Nothing is made smaller in many of them, so the PDF begins right after its name.
#[test]
fn a_pdf_in_a_zip() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let as_it_is = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("letter.pdf", as_it_is).unwrap();
    zip.write_all(&pdf("hello")).unwrap();
    assert_eq!(kind(&zip.finish().unwrap().into_inner()), "zip");
}
