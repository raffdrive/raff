//! Names of files and folders. Everything is allowed that a Linux disk can store.

use icu_normalizer::properties::CanonicalCombiningClassMap;
use icu_normalizer::{ComposingNormalizer, DecomposingNormalizer};

/// An "é" can be written in two ways that look the same, and Apple uses the other one. We always use
/// one way, so nobody gets two files that seem to have the same name.
pub fn normal(text: &str) -> String {
    ComposingNormalizer::new_nfc().normalize(text).into_owned()
}

/// To compare words as people do: without capitals, accents and the small signs of Arabic.
pub fn plain(text: &str) -> String {
    let marks = CanonicalCombiningClassMap::new();
    let letters = DecomposingNormalizer::new_nfkd().normalize(text).into_owned();
    let letters = letters.chars().filter(|letter| marks.get_u8(*letter) == 0 && *letter != 'ـ');
    let same = |letter| match letter {
        'ى' => 'ي',
        'ة' => 'ه',
        '’' => '\'',
        letter => letter,
    };
    letters.flat_map(char::to_lowercase).map(same).collect()
}

/// The name as we save it, or nothing if no file can have it.
pub fn checked(name: &str) -> Option<String> {
    let name = normal(name);
    let is_fine = !name.is_empty()
        && name.len() <= 255
        && !name.contains(['/', '\0'])
        && !matches!(name.as_str(), "." | "..");
    is_fine.then_some(name)
}

/// "Boat.jpg" is "Boat" and "jpg". A name can begin with a dot, and that is no ending.
pub fn split(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((first, ending)) if !first.is_empty() && ending.len() < 20 => (first, Some(ending)),
        _ => (name, None),
    }
}

/// Another name for a file whose own is taken: "Boat.jpg" becomes "Boat (2).jpg".
pub fn numbered(name: &str, number: usize) -> String {
    let (first, ending) = split(name);
    let ending = ending.map(|ending| format!(".{ending}")).unwrap_or_default();
    with_end(first, &format!(" ({number}){ending}"))
}

/// Both together. If that is too long for a name, the beginning gets shorter.
pub fn with_end(first: &str, end: &str) -> String {
    let room = first.floor_char_boundary(255_usize.saturating_sub(end.len()));
    first.get(..room).unwrap_or(first).to_owned() + end
}

#[cfg(test)]
mod tests {
    use super::{checked, numbered, plain};

    #[test]
    fn the_same_word_in_another_way() {
        assert_eq!(plain("Größe ÉTÉ cafe\u{301}"), "große ete cafe");
        assert_eq!(plain("الأُسبوع الماضى"), plain("الاسبوع الماضي"));
    }

    #[test]
    fn names() {
        for name in ["a", "Icon\r", " a ", "...", "что? <b>:*.txt", "\u{200f}مرحبا"] {
            assert_eq!(checked(name).as_deref(), Some(name));
        }
        assert_eq!(checked("cafe\u{301}").as_deref(), Some("caf\u{e9}"));
        for name in ["", ".", "..", "a/b", "a\0", &"é".repeat(128)] {
            assert_eq!(checked(name), None, "{name:?}");
        }
    }

    #[test]
    fn a_number_goes_before_the_ending() {
        assert_eq!(numbered("Boat.jpg", 2), "Boat (2).jpg");
        assert_eq!(numbered(".profile", 2), ".profile (2)");
        assert_eq!(numbered("notes", 10), "notes (10)");
        let long = numbered(&("é".repeat(125) + ".jpeg"), 2);
        assert!(long.ends_with("é (2).jpeg") && checked(&long).is_some(), "{long}");
    }
}
