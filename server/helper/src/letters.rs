//! Reads one line of writing: from its picture to its letters.
//!
//! The models are PP-OCR of PaddlePaddle (Apache 2.0): one for Latin letters, Chinese and Japanese, one
//! for Arabic letters and one for Cyrillic ones.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use image::RgbImage;
use rten::{Model, RunOptions, ThreadPool};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

use crate::Result;
use crate::lines::HEIGHT;

pub struct Reader {
    model: Model,
    letters: Vec<String>,
    is_arabic: bool,
}

#[derive(Debug, Default)]
pub struct Reading {
    pub text: String,
    /// In the middle for all letters, from 0 to 1.
    pub sure: f32,
    /// Many letters it is sure of are better than few. Less than nothing is only guessed.
    pub good: f32,
    pub letters: usize,
}

impl Reader {
    /// The model has this name, and the list of its letters too.
    pub fn open(folder: &Path, name: &str) -> Result<Self> {
        let model = Model::load_file(folder.join(name).with_extension("onnx"))?;
        let about = fs::read_to_string(folder.join(name).with_extension("yml"))?;
        Ok(Self { model, letters: letters(&about), is_arabic: name == "arabic" })
    }

    /// Letters that hang together are hard to tell apart if they stand close.
    pub const fn wider(&self) -> f32 {
        if self.is_arabic { 1.45 } else { 1.0 }
    }

    pub fn read(&self, line: &RgbImage, threads: &Arc<ThreadPool>) -> Result<Reading> {
        let (width, height) = (line.width() as usize, HEIGHT as usize);
        let mut given = Vec::with_capacity(line.len());
        for colour in [2, 1, 0] {
            let of = line.as_raw().iter().skip(colour).step_by(3);
            given.extend(of.map(|it| f32::from(*it) / 127.5 - 1.0));
        }
        let given = NdTensor::from_data([1, 3, height, width], given);
        let how = RunOptions::default().with_thread_pool(Some(Arc::clone(threads)));
        let answer: NdTensor<f32, 3> =
            self.model.run_one(given.view().into(), Some(how))?.try_into()?;
        Ok(self.understand(&answer.to_vec(), answer.size(2)))
    }

    /// For every small step to the right it says how sure it is of each letter. Nothing at all is the
    /// first one of them, and the same letter again is still the same one.
    fn understand(&self, answer: &[f32], many: usize) -> Reading {
        let (mut found, mut sum, mut before) = (Vec::new(), 0.0, 0);
        for step in answer.chunks(many.max(1)) {
            let best = step.iter().enumerate().max_by(|one, other| one.1.total_cmp(other.1));
            let Some((letter, sure)) = best else { continue };
            if letter != 0 && letter != before {
                found.extend(self.letters.get(letter - 1).map(String::as_str));
                sum += sure;
            }
            before = letter;
        }
        let letters = found.len();
        #[allow(clippy::cast_precision_loss, reason = "a line has a few hundred letters")]
        let many = letters.max(1) as f32;
        let text = if self.is_arabic { from_right(&found) } else { found.concat() };
        Reading { text, sure: sum / many, good: sum - 0.6 * many, letters }
    }
}

/// It sees an Arabic line from left to right. Numbers and Latin words in it are the right way round.
fn from_right(letters: &[&str]) -> String {
    let is_left = |letter: &&str| {
        letter
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || it.is_numeric() || ".:/%+-".contains(it))
    };
    let words = letters.chunk_by(|one, next| is_left(one) && is_left(next));
    words.rev().map(|word| word.concat()).collect()
}

/// The list in the file, one letter in a line: `  - a`. Some stand in quotes. The space is the last
/// one, and not in the file.
fn letters(about: &str) -> Vec<String> {
    let lines = about.lines().skip_while(|line| line.trim() != "character_dict:").skip(1);
    let letters = lines.map_while(|line| line.strip_prefix("  - ")).map(|letter| {
        let within = |quote| letter.strip_prefix(quote)?.strip_suffix(quote);
        if let Some(letter) = within('\'') {
            letter.replace("''", "'")
        } else if let Some(letter) = within('"') {
            letter.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            letter.into()
        }
    });
    letters.chain([" ".into()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_letters_is_understood() {
        let about = "Global:\n  a: b\n  character_dict:\n  - '!'\n  - ''''\n  - a\n  - \"\\\\\"\n  - \u{3000}\nEnd:\n  - x";
        assert_eq!(letters(about), ["!", "'", "a", "\\", "\u{3000}", " "]);
    }

    #[test]
    fn arabic_goes_to_the_left_but_numbers_do_not() {
        let line = ["2", "0", "2", "6", " ", "م", "ا", "ع"];
        assert_eq!(from_right(&line), "عام 2026");
        assert_eq!(from_right(&["١", "٤", " ", "ن", "م"]), "من ١٤");
        assert_eq!(from_right(&[]), "");
    }
}
