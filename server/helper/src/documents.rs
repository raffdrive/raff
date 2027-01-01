//! The words in a document.

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use office_oxide::cfb::CfbReader;
use office_oxide::{Document, DocumentFormat};
use pdf_oxide::PdfDocument;
use zip::ZipArchive;

use crate::pictures::again;
use crate::{Result, office, xml};

/// So many bytes of words are kept, about a thousand pages. Who looks for a word in a longer file
/// finds it by its beginning.
const MOST_KEPT: usize = 2 * 1024 * 1024;
/// So much is read for that: there can be a lot of empty space between the words.
const MOST_READ: usize = 4 * MOST_KEPT;
/// Bigger than this does not fit into the memory we have.
const BIGGEST: u64 = 100 * 1024 * 1024;

/// Between two pages in the words of a file.
pub const NEXT_PAGE: char = '\u{c}';

/// The words found so far. Says stop when there are enough.
#[derive(Default)]
pub struct Found {
    words: Vec<u8>,
    /// There is a [`NEXT_PAGE`] between the pages.
    has_pages: bool,
    /// Many documents look like something else at first.
    pub kind: Option<&'static str>,
}

impl Write for Found {
    fn write(&mut self, more: &[u8]) -> io::Result<usize> {
        if self.is_full() {
            return Err(io::Error::other("enough words"));
        }
        self.words.extend_from_slice(more);
        Ok(more.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Found {
    /// For what has pages.
    pub fn of_pages() -> Self {
        Self { has_pages: true, ..Self::default() }
    }

    pub const fn is_full(&self) -> bool {
        self.words.len() >= MOST_READ
    }

    /// All words with one space between them, or the sign for the next page.
    pub fn text(self) -> String {
        let mut text = String::new();
        let words = String::from_utf8_lossy(&self.words);
        for (number, page) in words.split(NEXT_PAGE).enumerate() {
            if number > 0 && self.has_pages {
                text.push(NEXT_PAGE);
            }
            for word in page.split_whitespace() {
                if text.len() + word.len() > MOST_KEPT {
                    return text;
                }
                let is_first = text.is_empty() || text.ends_with(NEXT_PAGE);
                text.push_str(if is_first { "" } else { " " });
                text.extend(word.chars().filter(|letter| !letter.is_control()));
            }
        }
        text
    }
}

/// Not every library can read a file piece by piece.
pub fn whole(mut file: impl Read + Seek) -> Result<Vec<u8>> {
    let bytes = file.seek(SeekFrom::End(0))?;
    if bytes > BIGGEST {
        return Err("too big".into());
    }
    let mut all = Vec::with_capacity(usize::try_from(bytes)?);
    again(file)?.read_to_end(&mut all)?;
    Ok(all)
}

pub fn pdf(pdf: &Arc<Vec<u8>>, found: &mut Found) -> Result<()> {
    let pdf = PdfDocument::from_bytes(Arc::clone(pdf))?;
    found.has_pages = true;
    for page in 0..pdf.page_count()? {
        if page > 0 {
            write!(found, "{NEXT_PAGE}")?;
        }
        // One page that cannot be read says nothing about the others.
        if let Ok(text) = pdf.extract_text(page) {
            write!(found, "{}", text.replace(NEXT_PAGE, " "))?;
        }
    }
    Ok(())
}

pub fn old_office(file: &File, found: &mut Found) -> Result<()> {
    let parts = CfbReader::new(file.try_clone()?)?;
    let has = |names: &[&str]| names.iter().any(|name| parts.has_root_entry(name));
    let is_sheet = has(&["Workbook", "Book"]);
    if has(&["EncryptedPackage"]) {
        Err("locked with a password".into()) // also the new ones look like this then
    } else if is_sheet || has(&["WordDocument", "PowerPoint Document"]) {
        found.kind = Some(if is_sheet { "sheet" } else { "doc" });
        // Which of the three it is, the library finds out by itself.
        words_of(file, DocumentFormat::Doc, found)
    } else {
        Ok(()) // Outlook and Windows itself also use this for many things
    }
}

fn words_of(file: &File, format: DocumentFormat, found: &mut Found) -> Result<()> {
    Ok(Document::from_reader(file.try_clone()?, format)?.write_plain_text(found)?)
}

pub fn zip(file: &File, found: &mut Found) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(file))?;
    let mut names: Vec<_> = zip.file_names().flatten().map(|name| name.into_owned()).collect();
    let has = |start: &str| names.iter().any(|name| name.starts_with(start));
    let is_libre = has("content.xml");
    let documents = ["word/", "ppt/", "META-INF/container.xml"];
    found.kind = if has("xl/") {
        Some("sheet")
    } else if is_libre || documents.into_iter().any(has) {
        Some("doc") // what of LibreOffice it is, only its name says
    } else {
        None
    };
    if has("word/") {
        words_of(file, DocumentFormat::Docx, found)
    } else if has("xl/") {
        words_of(file, DocumentFormat::Xlsx, found)
    } else if has("ppt/") {
        words_of(file, DocumentFormat::Pptx, found)
    } else if has("META-INF/container.xml") || is_libre {
        // A book is many small pages, everything of LibreOffice is one file.
        names.retain(|name| {
            name == "content.xml" || name.ends_with("html") || name.ends_with(".htm")
        });
        names.iter().try_for_each(|name| xml::words(BufReader::new(zip.by_name(name)?), found))
    } else {
        Ok(()) // any other zip: what is in there are files of their own
    }
}

pub fn rich(file: &File) -> Result<String> {
    let words = office::rich_words(&whole(file)?)?.into_bytes();
    Ok(Found { words, ..Found::default() }.text())
}

/// Everything a person can read in an editor: notes, code, logs, tables.
pub fn plain(file: &File, found: &mut Found) -> Result<()> {
    let mut bytes = Vec::new();
    file.take(MOST_READ as u64).read_to_end(&mut bytes)?;
    Ok(found.write_all(decoded(&bytes, bytes.len() < MOST_READ).as_bytes())?)
}

/// Old files from Windows do not say in which alphabet they are.
pub fn decoded(bytes: &[u8], is_whole: bool) -> Cow<'_, str> {
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, is_whole);
    detector.guess(None, Utf8Detection::Allow).decode(bytes).0
}
