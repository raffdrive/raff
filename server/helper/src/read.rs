//! What is inside one file. The answer comes in parts, each one as soon as it is known: what was
//! found before a crash still counts. If the last part is missing, the helper died.

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::sync::Arc;

use image::ImageFormat;

use crate::Result;
use crate::documents::{self, Found, NEXT_PAGE};
use crate::pictures::{self, LARGE, NoPicture, Picture, again};

/// Enough to tell what kind of file it is.
const START: usize = 8 * 1024;
/// A photo with fewer bytes is quickly on every screen, so it needs no large picture.
const SOON_THERE: u64 = 500 * 1024;

#[derive(Clone, Copy)]
pub enum Part {
    /// What it is, whatever its name says. If it comes twice, the last one is right.
    Kind = b'k' as isize,
    /// If it comes twice, the last one is right here too.
    Text = b't' as isize,
    /// A picture for a row or a tile.
    Small = b's' as isize,
    /// A picture for the whole screen, if the file itself is too big for that.
    Large = b'l' as isize,
    /// The last part: everything went well.
    End = b'.' as isize,
    /// The last part: something is wrong with this file. What came before still counts.
    Failed = b'!' as isize,
    /// The same, but with more memory it may go well.
    NeedsMore = b'?' as isize,
}

/// By what is in it: its name can say anything.
pub enum Kind {
    Pdf,
    /// Word, Excel and PowerPoint from before 2007.
    OldOffice,
    /// Most documents of today are a zip.
    Zip,
    Photo(ImageFormat),
    /// The photos of iPhones.
    Heic,
    Film,
    /// It can have a picture.
    Sound,
    /// RTF: letters of WordPad and many other programs.
    Rich,
    Text,
    Other,
}

pub fn read(file: &File, out: impl Write) -> Result<()> {
    let mut answer = Answer(out);
    match answer.about(file, &kind_of(file)?) {
        Ok(()) => answer.send(Part::End, &[]),
        Err(error) => {
            let part = if error.is::<NoPicture>() { Part::NeedsMore } else { Part::Failed };
            answer.send(part, why(&error.to_string()).as_bytes())
        }
    }
}

/// Whoever reads it next starts at its beginning.
pub fn kind_of(mut file: impl Read + Seek) -> Result<Kind> {
    let mut start = Vec::with_capacity(START);
    again(&mut file)?.take(START as u64).read_to_end(&mut start)?;
    file.rewind()?;
    Ok(kind(&start))
}

/// In words that everybody understands. What the library says comes below, for the log.
fn why(error: &str) -> String {
    let says = |word| error.to_lowercase().contains(word);
    if says("password") || says("encrypt") {
        "It is locked with a password.".into()
    } else if says("too big") {
        "It is too big.".into()
    } else if says("too long") {
        "It takes too long.".into()
    } else {
        format!("It is damaged, or of a kind that we do not know.\n{error}")
    }
}

struct Answer<Out>(Out);

impl Kind {
    const fn name(&self) -> Option<&'static str> {
        Some(match self {
            Self::Pdf => "pdf",
            Self::Zip => "zip",
            Self::Photo(_) | Self::Heic => "picture",
            Self::Film => "video",
            Self::Sound => "sound",
            Self::Rich => "doc",
            Self::Text => "text",
            Self::OldOffice | Self::Other => return None,
        })
    }
}

impl<Out: Write> Answer<Out> {
    fn about(&mut self, file: &File, kind: &Kind) -> Result<()> {
        if let Some(name) = kind.name() {
            self.send(Part::Kind, name.as_bytes())?;
        }
        match kind {
            Kind::Pdf => {
                let pdf = Arc::new(documents::whole(file)?);
                // A plan of a house can be too much to draw, and then its words are still there.
                let words = self.words(|found| documents::pdf(&pdf, found));
                self.send(Part::Small, &pictures::page(&pdf)?.small()?)?;
                words
            }
            Kind::OldOffice => self.words(|found| documents::old_office(file, found)),
            Kind::Zip => self.words(|found| documents::zip(file, found)),
            Kind::Rich => {
                // With the signs between the words, in case that it is too much for the library.
                self.words(|found| documents::plain(file, found))?;
                self.send(Part::Text, documents::rich(file)?.as_bytes())
            }
            Kind::Text => self.words(|found| documents::plain(file, found)),
            Kind::Photo(format) => {
                let (large, small) = pictures::photo(file, *format)?.both()?;
                self.send(Part::Small, &small)?;
                let is_needed = match format {
                    ImageFormat::Gif | ImageFormat::WebP => false, // they can move
                    ImageFormat::Tiff => true,                     // no browser shows it
                    _ => file.metadata()?.len() > SOON_THERE,
                };
                if is_needed { self.send(Part::Large, &large) } else { Ok(()) }
            }
            Kind::Heic => self.both(pictures::heic(file, LARGE)?),
            Kind::Film => self.both(pictures::film(file)?),
            // Many songs have no cover, and nothing is wrong with them.
            Kind::Sound => pictures::film(file).map_or(Ok(()), |cover| self.both(cover)),
            Kind::Other => Ok(()),
        }
    }

    /// What was found before something went wrong counts.
    fn words(&mut self, read: impl FnOnce(&mut Found) -> Result<()>) -> Result<()> {
        let mut found = Found::default();
        let done =
            read(&mut found).or_else(|error| if found.is_full() { Ok(()) } else { Err(error) });
        if let Some(name) = found.kind {
            self.send(Part::Kind, name.as_bytes())?;
        }
        let text = found.text();
        // A scan has pages without a word.
        if text.chars().any(|letter| letter != NEXT_PAGE) {
            self.send(Part::Text, text.as_bytes())?;
        }
        done
    }

    fn both(&mut self, picture: Picture) -> Result<()> {
        let (large, small) = picture.both()?;
        self.send(Part::Small, &small)?;
        self.send(Part::Large, &large)
    }

    fn send(&mut self, part: Part, bytes: &[u8]) -> Result<()> {
        send(&mut self.0, part, bytes)
    }
}

/// One letter, the length in four bytes, and then the part itself.
pub fn send(mut out: impl Write, part: Part, bytes: &[u8]) -> Result<()> {
    out.write_all(&[part as u8])?;
    out.write_all(&u32::try_from(bytes.len())?.to_be_bytes())?;
    out.write_all(bytes)?;
    Ok(out.flush()?)
}

fn kind(start: &[u8]) -> Kind {
    let is_control = |byte: &u8| matches!(byte, 0..=8 | 11 | 14..=26 | 28..=31);
    match start {
        [0xd0, 0xcf, 0x11, 0xe0, ..] => Kind::OldOffice,
        [b'{', b'\\', b'r', b't', b'f', ..] => Kind::Rich,
        [b'P', b'K', 3, 4, ..] => Kind::Zip, // the first file in it can be a PDF
        _ if start.windows(5).take(1024).any(|bytes| bytes == b"%PDF-") => Kind::Pdf,
        [_, _, _, _, b'f', b't', b'y', b'p', brand @ ..] => match brand {
            [b'h', b'e', b'i' | b'v', ..] | [b'm', b'i', b'f', b'1', ..] => Kind::Heic,
            [b'a', b'v', b'i', b'f', ..] => Kind::Heic,
            [b'M', b'4', b'A', ..] => Kind::Sound,
            _ => Kind::Film, // MP4 and QuickTime
        },
        [b'8', b'B', b'P', b'S', ..] => Kind::Heic, // Photoshop
        [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', ..]
        | [0x1a, 0x45, 0xdf, 0xa3, ..] // Matroska, WebM
        | [0, 0, 1, 0xba | 0xb3, ..] // MPEG
        | [b'F', b'L', b'V', ..] => Kind::Film,
        [b'I', b'D', b'3', ..] // MP3
        | [b'f', b'L', b'a', b'C', ..]
        | [b'O', b'g', b'g', b'S', ..] // also films
        | [0x30, 0x26, 0xb2, 0x75, ..] => Kind::Sound, // Windows Media, also films
        [0, 0, 1, 0, _, more, ..] if *more > 0 => Kind::Other, // an icon has not hundreds of pictures
        [0x47, rest @ ..] if rest.get(187) == Some(&0x47) => Kind::Film, // from a video camera
        _ => match image::guess_format(start) {
            Ok(format) => Kind::Photo(format),
            Err(_) if start.starts_with(b"\xff\xfe") || start.starts_with(b"\xfe\xff") => {
                Kind::Text // Windows, two bytes for a letter
            }
            Err(_) if start.iter().any(is_control) => Kind::Other,
            Err(_) => Kind::Text,
        },
    }
}
