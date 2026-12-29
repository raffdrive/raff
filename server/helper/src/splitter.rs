//! Cuts a text into the parts of words that the model for meanings knows, each with its number. It
//! begins with the letters, and puts the two together that belong together most, again and again.

use std::borrow::Cow;
use std::collections::HashMap;
use std::iter;

use serde::Deserialize;

use crate::Result;

/// The list that comes with the model. We only read what this kind of model has in it.
#[derive(Deserialize)]
struct List<'a> {
    #[serde(borrow)]
    model: Parts<'a>,
}

#[derive(Deserialize)]
struct Parts<'a> {
    #[serde(borrow)]
    vocab: HashMap<Text<'a>, u32>,
    #[serde(borrow)]
    merges: Vec<(Text<'a>, Text<'a>)>,
}

/// There are more than a million of them, so they are not copied.
#[derive(Deserialize, PartialEq, Eq, Hash)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

/// Two parts that become one.
struct Pair {
    both: u64,
    /// The lowest goes first.
    rank: usize,
    together: u32,
}

/// Every word begins with this letter.
const SPACE: char = '▁';

pub struct Splitter {
    letters: HashMap<char, u32>,
    /// For a letter that it does not know.
    bytes: Vec<u32>,
    pairs: Vec<Pair>,
}

impl Splitter {
    pub fn new(list: &str) -> Result<Self> {
        let List { model: Parts { vocab, merges } } = serde_json::from_str(list)?;
        let number = |text: &str| vocab.get(&Text(Cow::Borrowed(text))).copied();
        let unknown = number("<unk>").ok_or("it is another kind of list")?;
        let bytes = (0..=u8::MAX).map(|it| number(&format!("<0x{it:02X}>")).unwrap_or(unknown));
        let one = |(text, number): (&Text, &u32)| {
            let mut letters = text.0.chars();
            let letter = letters.next()?;
            letters.next().is_none().then_some((letter, *number))
        };
        let pair = |(rank, (a, b)): (usize, &(Text, Text))| {
            let both = both(number(&a.0)?, number(&b.0)?);
            Some(Pair { both, rank, together: number(&format!("{}{}", a.0, b.0))? })
        };
        let pairs: Option<Vec<_>> = merges.iter().enumerate().map(pair).collect();
        let mut pairs = pairs.ok_or("a part of a word is missing")?;
        pairs.sort_unstable_by_key(|pair| pair.both);
        Ok(Self { letters: vocab.iter().filter_map(one).collect(), bytes: bytes.collect(), pairs })
    }

    pub fn split(&self, text: &str) -> Vec<u32> {
        text.split_whitespace().flat_map(|word| self.word(word)).collect()
    }

    fn word(&self, word: &str) -> Vec<u32> {
        let mut parts = Vec::new();
        for letter in iter::once(SPACE).chain(word.chars()) {
            match self.letters.get(&letter) {
                Some(number) => parts.push(*number),
                None => {
                    let mut bytes = [0; 4];
                    let bytes = letter.encode_utf8(&mut bytes).bytes();
                    parts.extend(bytes.filter_map(|it| self.bytes.get(usize::from(it))));
                }
            }
        }
        loop {
            let pairs = parts.windows(2).enumerate().filter_map(|(at, two)| {
                let &[a, b] = two else { return None };
                let found = self.pairs.binary_search_by_key(&both(a, b), |pair| pair.both).ok()?;
                Some((at, self.pairs.get(found)?))
            });
            let Some((at, pair)) = pairs.min_by_key(|(_, pair)| pair.rank) else { return parts };
            parts.splice(at..at + 2, [pair.together]);
        }
    }
}

fn both(a: u32, b: u32) -> u64 {
    u64::from(a) << 32 | u64::from(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_pair_goes_first() {
        let list = r#"{ "version": "1.0", "model": { "vocab": {
            "<unk>": 0, "▁": 1, "a": 2, "b": 3, "c": 4, "\"": 5, "bc": 6, "ab": 7, "▁a": 8, "▁abc": 9,
            "<0xC3>": 10, "<0xA9>": 11
        }, "merges": [["b", "c"], ["a", "b"], ["▁", "a"], ["▁a", "bc"]] } }"#;
        let splitter = Splitter::new(list).unwrap();
        assert_eq!(splitter.split("abc"), [9]); // and not "ab" with "c"
        assert_eq!(splitter.split(" ab\n\nabc "), [1, 7, 9]);
        assert_eq!(splitter.split("\"é"), [1, 5, 10, 11]);
        assert_eq!(splitter.split("é…").len(), 6);
        assert!(splitter.split("  ").is_empty());
        assert!(Splitter::new(r#"{ "model": { "vocab": {}, "merges": [] } }"#).is_err());
    }
}
