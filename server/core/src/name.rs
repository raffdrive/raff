//! Names of files and folders. Everything is allowed that a Linux disk can store.

use icu_normalizer::ComposingNormalizer;

/// The name as we save it, or nothing if no file can have it. An "é" can be written in two ways that
/// look the same, and Apple uses the other one. We always use one way, so nobody gets two files that
/// seem to have the same name.
pub fn checked(name: &str) -> Option<String> {
    let name = ComposingNormalizer::new_nfc().normalize(name).into_owned();
    let is_fine = !name.is_empty()
        && name.len() <= 255
        && !name.contains(['/', '\0'])
        && !matches!(name.as_str(), "." | "..");
    is_fine.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::checked;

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
}
