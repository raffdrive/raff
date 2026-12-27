//! What is inside one file. The answer comes in parts, each one as soon as it is known: what was
//! found before a crash still counts.

use std::fs::File;
use std::io::Write;
use std::os::unix::fs::FileExt;

use crate::Result;
use crate::documents::{self, Found};

/// Enough to tell what kind of file it is.
const START: usize = 8 * 1024;

#[derive(Clone, Copy)]
pub enum Part {
    Text = b't' as isize,
    /// Nothing comes after it. Without this one, the helper died.
    End = b'.' as isize,
}

/// One letter, the length in four bytes, and then the part itself.
fn send(out: &mut impl Write, part: Part, bytes: &[u8]) -> Result<()> {
    out.write_all(&[part as u8])?;
    out.write_all(&u32::try_from(bytes.len())?.to_be_bytes())?;
    out.write_all(bytes)?;
    Ok(out.flush()?)
}

/// By what is in it: its name can say anything.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Pdf,
    /// Word, Excel and PowerPoint from before 2007.
    OldOffice,
    /// Most documents of today are a zip.
    Zip,
    Text,
    Other,
}

pub fn read(file: &File, out: &mut impl Write) -> Result<()> {
    let mut start = vec![0; START];
    let bytes = file.read_at(&mut start, 0)?;
    start.truncate(bytes);
    let mut found = Found::default();
    // Whatever is wrong with this file: it has no words then, and that is an answer too.
    let read = match kind(&start) {
        Kind::Pdf => documents::pdf(file, &mut found),
        Kind::OldOffice => documents::old_office(file, &mut found),
        Kind::Zip => documents::zip(file, &mut found),
        Kind::Text => documents::plain(file, &mut found),
        Kind::Other => Ok(()),
    };
    if let Err(error) = read {
        eprintln!("{error}");
    }
    let text = found.text();
    if !text.is_empty() {
        send(out, Part::Text, text.as_bytes())?;
    }
    send(out, Part::End, &[])
}

fn kind(start: &[u8]) -> Kind {
    let is_control = |byte: &u8| matches!(byte, 0..=8 | 11 | 14..=26 | 28..=31);
    match start {
        _ if start.windows(5).take(1024).any(|bytes| bytes == b"%PDF-") => Kind::Pdf,
        [0xd0, 0xcf, 0x11, 0xe0, ..] => Kind::OldOffice,
        [b'P', b'K', 3, 4, ..] => Kind::Zip,
        [0xff, 0xfe, ..] | [0xfe, 0xff, ..] => Kind::Text, // Windows, two bytes for a letter
        _ if start.iter().any(is_control) => Kind::Other,
        _ => Kind::Text,
    }
}
