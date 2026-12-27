//! The words between the tags: LibreOffice and books. 40 lines instead of a library for each.

use std::io::{BufRead, Write};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;

use crate::Result;
use crate::documents::Found;

pub fn words(xml: impl BufRead, found: &mut Found) -> Result<()> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().check_end_names = false; // books are written by people too
    let mut place = Vec::new();
    let mut not_words = 0_u32;
    loop {
        place.clear();
        match reader.read_event_into(&mut place)? {
            Event::Start(tag) if is_code(tag.local_name().as_ref()) => not_words += 1,
            Event::End(tag) if is_code(tag.local_name().as_ref()) => {
                not_words = not_words.saturating_sub(1);
            }
            // Bold letters in the middle of a word do not end it, everything else does.
            Event::End(tag) if !matches!(tag.local_name().as_ref(), "span" | "b" | "i" | "em") => {
                found.write_all(b" ")?;
            }
            Event::Start(tag) if tag.local_name().as_ref() == "br" => found.write_all(b" ")?,
            Event::Empty(_) => found.write_all(b" ")?,
            Event::Text(text) if not_words == 0 => found.write_all(text.as_bytes())?,
            Event::GeneralRef(letter) if not_words == 0 => match letter.resolve_char_ref()? {
                Some(letter) => write!(found, "{letter}")?,
                None => {
                    let known = resolve_predefined_entity(letter.as_ref()).unwrap_or(" ");
                    found.write_all(known.as_bytes())?;
                }
            },
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

fn is_code(tag: &str) -> bool {
    matches!(tag, "script" | "style")
}
