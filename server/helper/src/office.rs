//! Letters, tables and slides as a PDF, which every browser can show.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::sync::Arc;

use image::ImageFormat;
use office_oxide::cfb::CfbReader;
use ooxmlsdk_pdf::{
    PdfOptions, convert_doc, convert_docx, convert_ppt, convert_pptx, convert_xls, convert_xlsx,
};
use zip::ZipArchive;

use crate::Result;
use crate::pictures::{Picture, again, page};
use crate::read::{Kind, Part, kind_of, send};

/// The whole document. Tables have too many pages for that, and a better way to be seen.
pub fn pdf(file: &File, mut out: impl Write) -> Result<()> {
    let options = PdfOptions::default();
    let input = || Ok::<_, Box<dyn std::error::Error>>(BufReader::new(again(file)?));
    let pdf = match what(file)? {
        What::Docx => convert_docx(input()?, options)?,
        What::Pptx => convert_pptx(input()?, options)?,
        What::Doc => convert_doc(input()?, options)?,
        What::Ppt => convert_ppt(input()?, options)?,
        What::Xlsx | What::Xls => return Err("a table".into()),
        What::Libre => return Err("only its first page can be shown".into()),
    };
    Ok(out.write_all(&pdf)?)
}

/// A small picture of the first page.
pub fn cover(file: &File, out: impl Write) -> Result<()> {
    let mut options = PdfOptions::default();
    options.general.page_range = Some("1".into());
    let what = what(file)?;
    let input = BufReader::new(again(file)?);
    let pdf = match what {
        What::Docx => convert_docx(input, options)?,
        What::Pptx => convert_pptx(input, options)?,
        What::Xlsx => convert_xlsx(input, options)?,
        What::Doc => convert_doc(input, options)?,
        What::Ppt => convert_ppt(input, options)?,
        What::Xls => convert_xls(input, options)?,
        What::Libre => {
            let mut png = Vec::new();
            ZipArchive::new(input)?.by_name(LIBRE_PAGE)?.read_to_end(&mut png)?;
            let page = image::load_from_memory_with_format(&png, ImageFormat::Png)?;
            return send(out, Part::Small, &Picture(page.into_rgb8().into()).small()?);
        }
    };
    send(out, Part::Small, &page(&Arc::new(pdf))?.small()?)
}

/// LibreOffice draws the first page itself and puts it into every file that it saves.
const LIBRE_PAGE: &str = "Thumbnails/thumbnail.png";

enum What {
    Docx,
    Xlsx,
    Pptx,
    Doc,
    Xls,
    Ppt,
    Libre,
}

fn what(file: &File) -> Result<What> {
    match kind_of(file)? {
        Kind::Zip => {
            let zip = ZipArchive::new(BufReader::new(again(file)?))?;
            let has = |name| zip.index_for_name(name).is_some();
            if has("word/document.xml") {
                Ok(What::Docx)
            } else if has("xl/workbook.xml") {
                Ok(What::Xlsx)
            } else if has("ppt/presentation.xml") {
                Ok(What::Pptx)
            } else if has(LIBRE_PAGE) {
                Ok(What::Libre)
            } else {
                Err("no document of Office".into())
            }
        }
        Kind::OldOffice => {
            let parts = CfbReader::new(again(file)?.try_clone()?)?;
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
