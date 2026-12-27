//! The words in a document.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::sync::Arc;

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use office_oxide::{Document, DocumentFormat};
use pdf_oxide::PdfDocument;
use zip::ZipArchive;

use crate::{Result, xml};

/// So many bytes of words are kept, about a thousand pages. Who looks for a word in a longer file
/// finds it by its beginning.
const MOST_KEPT: usize = 2 * 1024 * 1024;
/// So much is read for that: there can be a lot of empty space between the words.
const MOST_READ: usize = 4 * MOST_KEPT;
/// Bigger than this does not fit into the memory we have.
const BIGGEST: u64 = 100 * 1024 * 1024;

/// The words found so far. Says stop when there are enough.
#[derive(Default)]
pub struct Found(Vec<u8>);

impl Write for Found {
    fn write(&mut self, more: &[u8]) -> io::Result<usize> {
        if self.0.len() >= MOST_READ {
            return Err(io::Error::other("enough words"));
        }
        self.0.extend_from_slice(more);
        Ok(more.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Found {
    /// All words with one space between them.
    pub fn text(self) -> String {
        let mut text = String::new();
        for word in String::from_utf8_lossy(&self.0).split_whitespace() {
            if text.len() + word.len() > MOST_KEPT {
                break;
            }
            text.push_str(if text.is_empty() { "" } else { " " });
            text.extend(word.chars().filter(|letter| !letter.is_control()));
        }
        text
    }
}

pub fn pdf(file: &File, found: &mut Found) -> Result<()> {
    let bytes = file.metadata()?.len();
    if bytes > BIGGEST {
        return Err("too big".into());
    }
    let mut all = Vec::with_capacity(usize::try_from(bytes)?);
    BufReader::new(file).read_to_end(&mut all)?;
    let pdf = PdfDocument::from_bytes(Arc::new(all))?;
    for page in 0..pdf.page_count()? {
        // One page that cannot be read says nothing about the others.
        if let Ok(text) = pdf.extract_text(page) {
            writeln!(found, "{text}")?;
        }
    }
    Ok(())
}

pub fn old_office(file: &File, found: &mut Found) -> Result<()> {
    // Which of the three it is, the library finds out by itself.
    office(file, DocumentFormat::Doc, found)
}

fn office(file: &File, format: DocumentFormat, found: &mut Found) -> Result<()> {
    Ok(Document::from_reader(file.try_clone()?, format)?.write_plain_text(found)?)
}

pub fn zip(file: &File, found: &mut Found) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(file))?;
    let mut names: Vec<_> = zip.file_names().flatten().map(|name| name.into_owned()).collect();
    let has = |start: &str| names.iter().any(|name| name.starts_with(start));
    if has("word/") {
        office(file, DocumentFormat::Docx, found)
    } else if has("xl/") {
        office(file, DocumentFormat::Xlsx, found)
    } else if has("ppt/") {
        office(file, DocumentFormat::Pptx, found)
    } else if has("META-INF/container.xml") || has("content.xml") {
        // A book is many small pages, everything of LibreOffice is one file.
        names.retain(|name| {
            name == "content.xml" || name.ends_with("html") || name.ends_with(".htm")
        });
        names.iter().try_for_each(|name| xml::words(BufReader::new(zip.by_name(name)?), found))
    } else {
        Ok(()) // any other zip: what is in there are files of their own
    }
}

/// Everything a person can read in an editor: notes, code, logs, tables.
pub fn plain(file: &File, found: &mut Found) -> Result<()> {
    let mut bytes = Vec::new();
    file.take(MOST_READ as u64).read_to_end(&mut bytes)?;
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(&bytes, bytes.len() < MOST_READ);
    // Old files from Windows do not say in which alphabet they are.
    let (text, ..) = detector.guess(None, Utf8Detection::Allow).decode(&bytes);
    Ok(found.write_all(text.as_bytes())?)
}
