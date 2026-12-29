//! Cuts a long text into pieces that are about one thing each, as far as that is possible.

use serde::Serialize;

use crate::documents::NEXT_PAGE;

/// So many letters are in a piece at most. The model takes about two of these at once.
const LONGEST: usize = 900;
/// So many pieces of one text are enough: a book of 60 pages.
const MOST: usize = 200;
/// With fewer real words, a piece says nothing.
const FEWEST_WORDS: usize = 3;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Piece {
    /// Where it begins, in bytes.
    pub at: usize,
    pub text: String,
}

pub fn pieces(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut at = 0;
    while pieces.len() < MOST {
        let rest = text.get(at..).unwrap_or_default();
        let blank = rest.len() - rest.trim_start().len();
        let rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let length = end(rest);
        let piece = rest.get(..length).unwrap_or(rest);
        if says_something(piece) {
            pieces.push(Piece { at: at + blank, text: piece.replace(NEXT_PAGE, " ") });
        }
        at += blank + length;
    }
    pieces
}

/// Where the next piece ends: at the end of a page, a paragraph, a sentence or a word, whatever
/// comes first and leaves enough.
fn end(text: &str) -> usize {
    let Some((most, _)) = text.char_indices().nth(LONGEST) else { return text.len() };
    let text = text.get(..most).unwrap_or(text);
    let last = |end: &str| text.rfind(end).map(|at| at + end.len());
    let ends: [(&[&str], usize); 4] = [
        (&["\u{c}"], most / 4),
        (&["\n\n"], most / 2),
        (&[". ", ".\n", "! ", "? ", "؟ ", "。", "\n"], most / 2),
        (&[" "], 1),
    ];
    let best = ends.iter().find_map(|(ends, least)| {
        ends.iter().filter_map(|end| last(end)).max().filter(|at| at >= least)
    });
    best.unwrap_or(most)
}

/// A page full of numbers is about nothing.
fn says_something(piece: &str) -> bool {
    let is_word = |word: &&str| word.chars().filter(|it| it.is_alphabetic()).nth(1).is_some();
    let without_spaces = |it: char| ('\u{3040}'..='\u{9fff}').contains(&it);
    piece.split_whitespace().filter(is_word).nth(FEWEST_WORDS - 1).is_some()
        || piece.chars().filter(|it| without_spaces(*it)).nth(FEWEST_WORDS).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_where_a_thought_ends() {
        assert_eq!(pieces("  \n"), []);
        assert_eq!(pieces("12.50 13.00 x y 99"), []);
        let short = pieces(" The lease ends in March.");
        assert_eq!(short, [Piece { at: 1, text: "The lease ends in March.".into() }]);
        assert_eq!(pieces("私は東京大学で勉強しています").len(), 1);

        let sentence = "The harbour is open. ";
        let long = sentence.repeat(100);
        let all = pieces(&long);
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|it| it.text.ends_with("open. ")), "{all:?}");
        assert!(all.iter().all(|it| long.get(it.at..).unwrap().starts_with(&it.text)));

        let two = [&sentence.repeat(25), "\n\nAnother thing: ", &sentence.repeat(40)].concat();
        assert!(pieces(&two)[1].text.starts_with("Another thing"));
        let pages = [&sentence.repeat(12), "\u{c}", &sentence.repeat(40)].concat();
        assert_eq!(pieces(&pages)[1].at, sentence.len() * 12 + 1);
        // No space, no end: also these are cut, and never inside a letter.
        assert_eq!(pieces(&"ö".repeat(5000)), []);
        assert_eq!(pieces(&"aö ".repeat(1_000_000)).len(), MOST);
    }
}
