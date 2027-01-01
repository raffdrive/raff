//! Letters, tables and slides as a PDF, which every browser can show.

use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::sync::Arc;

use image::ImageFormat;
use office_oxide::cfb::CfbReader;
use oficrab_core::sheet::Surroundings;
use oficrab_core::word::Metadata;
use oficrab_core::{Diagnostics, Limits};
use oficrab_layout::{
    FontLibrary, Layout, layout_presentation, layout_word, layout_workbook, word_text,
};
use oficrab_odf::{import_odp, import_ods, import_odt};
use oficrab_pdf::export_pdf;
use oficrab_rtf::import_rtf;
use ooxmlsdk_pdf::{
    PdfOptions, convert_doc, convert_docx, convert_ppt, convert_pptx, convert_xls, convert_xlsx,
};
use zip::ZipArchive;

use crate::Result;
use crate::documents::whole;
use crate::pictures::{Picture, again, page};
use crate::read::{Kind, Part, kind_of, send};
use crate::unlock::Input;

/// The whole document. Tables have too many pages for that, and a better way to be seen.
pub fn pdf(file: &mut dyn Input, mut out: impl Write) -> Result<()> {
    let what = what(file)?;
    if matches!(what, What::Xlsx | What::Xls | What::Ods) {
        return Err("a table".into());
    }
    Ok(out.write_all(&pages(file, &what, false)?)?)
}

/// A small picture of the first page.
pub fn cover(file: &mut dyn Input, out: impl Write) -> Result<()> {
    let what = what(file)?;
    let first = match what {
        // To draw a big table takes seconds and a lot of memory.
        What::Ods | What::Libre => its_own(file).or_else(|_| drawn(file, &what)),
        _ => drawn(file, &what).or_else(|_| its_own(file)),
    };
    send(out, Part::Small, &first?.small()?)
}

fn drawn(file: &mut dyn Input, what: &What) -> Result<Picture> {
    page(&Arc::new(pages(file, what, true)?))
}

/// LibreOffice draws the first page itself and puts it into every file that it saves.
const LIBRE_PAGE: &str = "Thumbnails/thumbnail.png";

fn its_own(file: &mut dyn Input) -> Result<Picture> {
    let mut png = Vec::new();
    ZipArchive::new(BufReader::new(again(file)?))?.by_name(LIBRE_PAGE)?.read_to_end(&mut png)?;
    let page = image::load_from_memory_with_format(&png, ImageFormat::Png)?;
    Ok(Picture(page.into_rgb8().into()))
}

/// The words of a letter in RTF. Between them are a lot of signs that nobody typed.
pub fn rich_words(file: &[u8]) -> Result<String> {
    Ok(word_text(&import_rtf(file, &Limits::default(), true)?.0))
}

fn pages(file: &mut dyn Input, what: &What, only_first: bool) -> Result<Vec<u8>> {
    let file = again(file)?;
    let mut options = PdfOptions::default();
    options.general.page_range = only_first.then(|| "1".into());
    Ok(match what {
        What::Docx => convert_docx(BufReader::new(file), options)?,
        What::Pptx => convert_pptx(BufReader::new(file), options)?,
        What::Xlsx => convert_xlsx(BufReader::new(file), options)?,
        What::Doc => convert_doc(BufReader::new(file), options)?,
        What::Ppt => convert_ppt(BufReader::new(file), options)?,
        What::Xls => convert_xls(BufReader::new(file), options)?,
        What::Odt | What::Ods | What::Odp | What::Rtf => libre(&whole(file)?, what, only_first)?,
        What::Libre => return Err("only its first page can be shown".into()),
    })
}

fn libre(file: &[u8], what: &What, only_first: bool) -> Result<Vec<u8>> {
    let (limits, around) = (Limits::default(), Surroundings::default());
    let fonts = FontLibrary::new(true, &[] as &[&Path])?;
    let (mut layout, about): (Layout, Metadata) = match what {
        What::Ods => {
            let (book, _) = import_ods(file, &around, &limits)?;
            (layout_workbook(&book, &fonts, &limits)?.0, book.metadata)
        }
        What::Odp => {
            let (slides, _) = import_odp(file, &around, &limits)?;
            (layout_presentation(&slides, &fonts, &limits)?.0, slides.metadata)
        }
        _ => {
            let import = if matches!(what, What::Rtf) { import_rtf } else { import_odt };
            let (letter, _) = import(file, &limits, false)?;
            (layout_word(&letter, &fonts, &limits)?.0, letter.metadata)
        }
    };
    if only_first {
        layout.pages.truncate(1);
        layout.headings.clear();
        layout.bookmarks.clear();
    }
    Ok(export_pdf(&layout, &about, &limits, &mut Diagnostics::default())?)
}

enum What {
    Docx,
    Xlsx,
    Pptx,
    Doc,
    Xls,
    Ppt,
    Odt,
    Ods,
    Odp,
    Rtf,
    /// Drawings and everything else of LibreOffice.
    Libre,
}

fn what(file: &mut dyn Input) -> Result<What> {
    match kind_of(&mut *file)? {
        Kind::Rich => Ok(What::Rtf),
        Kind::Zip => {
            let mut zip = ZipArchive::new(BufReader::new(again(file)?))?;
            let has = |name| zip.index_for_name(name).is_some();
            if has("word/document.xml") {
                Ok(What::Docx)
            } else if has("xl/workbook.xml") {
                Ok(What::Xlsx)
            } else if has("ppt/presentation.xml") {
                Ok(What::Pptx)
            } else {
                let has_page = has(LIBRE_PAGE);
                // Its first file says what it is.
                let mut kind = String::new();
                zip.by_name("mimetype")?.take(100).read_to_string(&mut kind)?;
                let kind = kind.trim().trim_start_matches("application/vnd.oasis.opendocument.");
                match kind.trim_end_matches("-template") {
                    "text" => Ok(What::Odt),
                    "spreadsheet" => Ok(What::Ods),
                    "presentation" => Ok(What::Odp),
                    _ if has_page => Ok(What::Libre),
                    _ => Err("no document of Office".into()),
                }
            }
        }
        Kind::OldOffice => {
            let parts = CfbReader::new(again(file)?)?;
            if parts.has_root_entry("WordDocument") {
                Ok(What::Doc)
            } else if parts.has_root_entry("PowerPoint Document") {
                Ok(What::Ppt)
            } else if parts.has_root_entry("Workbook") {
                Ok(What::Xls)
            } else {
                Err("no document of Office".into())
            }
        }
        _ => Err("no document of Office".into()),
    }
}
