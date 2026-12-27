//! What a word is, the same way for files and for questions. Capitals, accents and the small signs
//! of Arabic make no difference: whoever types "resume" or "كتاب" finds "Résumé" and "الكِتَاب".

use std::iter;
use std::ops::Range;

use icu_normalizer::DecomposingNormalizerBorrowed;
use icu_normalizer::properties::CanonicalCombiningClassMapBorrowed;

/// Longer ones are not words but data. Nobody looks for them.
const LONGEST: usize = 64;

pub struct Word {
    /// Where it is, in bytes.
    pub at: Range<usize>,
    pub text: String,
}

pub fn words(text: &str) -> impl Iterator<Item = Word> + Send + '_ {
    let mut letters = text.char_indices().peekable();
    iter::from_fn(move || {
        loop {
            let (from, first) = letters.next()?;
            if !first.is_alphanumeric() {
                continue;
            }
            let mut to = from + first.len_utf8();
            if !is_alone(first) {
                let goes_on = |letter: char| {
                    (letter.is_alphanumeric() && !is_alone(letter)) || is_sign(letter)
                };
                while let Some((at, letter)) = letters.next_if(|(_, letter)| goes_on(*letter)) {
                    to = at + letter.len_utf8();
                }
            }
            let text = usual(text.get(from..to)?);
            if !text.is_empty() && text.len() <= LONGEST {
                return Some(Word { at: from..to, text });
            }
        }
    })
}

/// Chinese, Japanese, Thai and their neighbours have no spaces, and where a word ends is a guess.
/// So every letter counts as a word, and a question looks for its letters in this order.
fn is_alone(letter: char) -> bool {
    matches!(letter,
        '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'
        | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// An accent, or a short vowel in Arabic or Hebrew: something above or below another letter.
fn is_sign(letter: char) -> bool {
    !letter.is_ascii() && CanonicalCombiningClassMapBorrowed::new().get_u8(letter) != 0
}

fn usual(word: &str) -> String {
    if word.is_ascii() {
        return word.to_ascii_lowercase();
    }
    let word: String = DecomposingNormalizerBorrowed::new_nfkd()
        .normalize_iter(word.chars())
        .filter(|letter| !is_sign(*letter) && *letter != 'ـ')
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'ى' => 'ي',
            'ة' => 'ه',
            '٠'..='٩' => digit(letter, '٠'),
            '۰'..='۹' => digit(letter, '۰'),
            _ => letter,
        })
        .collect();
    // "The", and "and the", "in the", "like the", "so the" are part of the word in Arabic.
    let short =
        ["وال", "بال", "كال", "فال", "لل", "ال"].iter().find_map(|the| word.strip_prefix(the));
    match short {
        Some(short) if short.chars().count() >= 3 => short.into(),
        _ => word,
    }
}

fn digit(letter: char, zero: char) -> char {
    char::from_digit(u32::from(letter) - u32::from(zero), 10).unwrap_or(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<String> {
        words(text).map(|word| word.text).collect()
    }

    #[test]
    fn words_of_many_languages() {
        assert_eq!(
            all("The Résumé, my_file.txt (2024)"),
            ["the", "resume", "my", "file", "txt", "2024"]
        );
        assert_eq!(all("e\u{301}te\u{301} ÜBER"), ["ete", "uber"]);
        assert_eq!(
            all("الكِتَاب وكتـاب أحمد ٢٠٢٤ مدرسة"),
            ["كتاب", "وكتاب", "احمد", "2024", "مدرسه"]
        );
        assert_eq!(all("عقد الإيجار والمدرسة"), ["عقد", "ايجار", "مدرسه"]);
        assert_eq!(all("北京大学 PDF ไทย"), ["北", "京", "大", "学", "pdf", "ไ", "ท", "ย"]);
        assert_eq!(all(&format!("a {} b", "x".repeat(100))), ["a", "b"]);
    }

    #[test]
    fn every_word_knows_where_it_is() {
        let text = "Der Größte: 大学";
        let found: Vec<_> = words(text).map(|word| text.get(word.at).unwrap()).collect();
        assert_eq!(found, ["Der", "Größte", "大", "学"]);
    }
}
