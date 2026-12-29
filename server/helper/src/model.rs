//! The model that knows what a text is about: 384 numbers for a text of any language. Texts about the
//! same thing have similar numbers, also with other words and in other languages.
//!
//! It is `bekko-embedding-v1-a25m` with small numbers (MIT). More than half of it is a table with a line
//! for every part of a word. A text needs a few hundred lines of it, so they stay on the disk.

use std::fs::{self, File};
use std::ops::Range;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::Arc;

use rten::{Model, NodeId, RunOptions, ThreadPool};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

use crate::Result;
use crate::splitter::Splitter;

/// Also the name for the index, so another model begins with an empty one.
pub const NAME: &str = "bekko-a25m-44f0b8a-u8";
pub const NUMBERS: usize = 384;
/// Whatever comes after so many parts of words does not count.
const MOST: usize = 510;
const BEGIN: u32 = 2;
const END: u32 = 1;

/// What the table is called in it, and where its lines go in.
const TABLE: &str = "embeddings.tok_embeddings.weight_quantized";
/// How a byte in it becomes a number again.
const ZERO: f32 = 128.0;
const SCALE: f32 = 0.005_699_273;
const LINES: &str = "/embeddings/tok_embeddings/Gather_output_0";
/// These two steps we do ourselves: take the lines, and make them numbers again.
const OURS: [&str; 2] = ["/embeddings/tok_embeddings/Gather_output_0_quantized", LINES];

pub struct Meanings {
    splitter: Splitter,
    model: Model,
    lines: NodeId,
    words: NodeId,
    is_there: NodeId,
    answer: NodeId,
    table: Table,
}

struct Table {
    file: File,
    from: u64,
}

impl Meanings {
    pub fn open(folder: &Path) -> Result<Self> {
        let splitter = Splitter::new(&fs::read_to_string(folder.join("tokenizer.json"))?)?;
        let (small, table) = without_table(File::open(folder.join("model.onnx"))?)?;
        let model = Model::load(small)?;
        let id = |name| model.node_id(name);
        let (lines, words) = (id(LINES)?, id("input_ids")?);
        let (is_there, answer) = (id("attention_mask")?, id("last_hidden_state")?);
        Ok(Self { splitter, lines, words, is_there, answer, model, table })
    }

    /// Nothing if there are no words in it.
    pub fn of(&self, text: &str, threads: &Arc<ThreadPool>) -> Result<Option<[f32; NUMBERS]>> {
        let mut words = self.splitter.split(text);
        if words.is_empty() {
            return Ok(None);
        }
        words.truncate(MOST);
        words.insert(0, BEGIN);
        words.push(END);
        let many = words.len();
        let mut lines = Vec::with_capacity(many * NUMBERS);
        for word in &words {
            self.table.line(*word, &mut lines)?;
        }
        let lines = NdTensor::from_data([1, many, NUMBERS], lines);
        let words = words.into_iter().map(u32::cast_signed).collect::<Vec<_>>();
        let words = NdTensor::from_data([1, many], words);
        let all = NdTensor::from_data([1, many], vec![1_i32; many]);
        let given = vec![
            (self.lines, lines.view().into()),
            (self.words, words.view().into()),
            (self.is_there, all.view().into()),
        ];
        let how = RunOptions::default().with_thread_pool(Some(Arc::clone(threads)));
        let answer = self.model.run(given, &[self.answer], Some(how))?;
        let answer = answer.into_iter().next().ok_or("no answer")?;
        let answer: NdTensor<f32, 3> = answer.try_into()?;
        // Every part of a word says something about the whole. The sum of that is the meaning.
        let mut sum = [0.0; NUMBERS];
        for word in answer.to_vec().as_chunks::<NUMBERS>().0 {
            for (sum, one) in sum.iter_mut().zip(word) {
                *sum += one;
            }
        }
        Ok(Some(sum))
    }
}

impl Table {
    fn line(&self, word: u32, to: &mut Vec<f32>) -> Result<()> {
        let mut line = [0; NUMBERS];
        self.file.read_exact_at(&mut line, self.from + u64::from(word) * NUMBERS as u64)?;
        to.extend(line.iter().map(|it| (f32::from(*it) - ZERO) * SCALE));
        Ok(())
    }
}

/// A piece of the file, which is a protobuf message: its number, and where it is. What it says is at
/// its end.
struct Piece {
    number: u64,
    all: Range<u64>,
    says: Range<u64>,
}

fn pieces(file: &File, within: Range<u64>) -> Result<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut at = within.start;
    while at < within.end {
        let mut head = [0; 20];
        let read = file.read_at(&mut head, at)?;
        let mut head = head.iter().take(read);
        let mut number = || {
            let mut number = 0;
            for (place, byte) in head.by_ref().take(10).enumerate() {
                number |= u64::from(byte & 127) << (7 * place).min(63);
                if byte & 128 == 0 {
                    return Ok((number, place as u64 + 1));
                }
            }
            Err("the model is damaged")
        };
        let (kind, mut before) = number()?;
        let long = match kind & 7 {
            0 => number()?.1,
            1 => 8,
            5 => 4,
            _ => {
                let (long, bytes) = number()?;
                before += bytes;
                long
            }
        };
        let says = at + before..(at + before).checked_add(long).ok_or("the model is damaged")?;
        pieces.push(Piece { number: kind >> 3, all: at..says.end, says: says.clone() });
        at = says.end;
    }
    Ok(pieces)
}

fn read(file: &File, at: &Range<u64>) -> Result<Vec<u8>> {
    let mut bytes = vec![0; usize::try_from(at.end - at.start)?];
    file.read_exact_at(&mut bytes, at.start)?;
    Ok(bytes)
}

/// A piece with this number that is not as short as a number.
fn put(number: u8, says: &[u8], to: &mut Vec<u8>) {
    to.push(number << 3 | 2);
    let mut long = says.len();
    while long > 127 {
        to.push((long & 127) as u8 | 128);
        long >>= 7;
    }
    to.push(long as u8);
    to.extend_from_slice(says);
}

/// The model takes the lines of the table instead of looking them up itself. The numbers of the
/// pieces are those of `onnx.proto`.
fn without_table(file: File) -> Result<(Vec<u8>, Table)> {
    let (mut before, mut graph) = (Vec::new(), None);
    for piece in pieces(&file, 0..file.metadata()?.len())? {
        match piece.number {
            7 => graph = Some(piece.says),
            _ => before.extend(read(&file, &piece.all)?),
        }
    }
    let (mut rest, mut from) = (Vec::new(), None);
    for piece in pieces(&file, graph.ok_or("it is no model")?)? {
        // The name of a table, or what comes out of a step.
        let named = match piece.number {
            5 => 8,
            1 => 2,
            _ => 0,
        };
        let inside = if named == 0 { vec![] } else { pieces(&file, piece.says.clone())? };
        let name = inside.iter().find(|it| it.number == named).map(|it| read(&file, &it.says));
        let name = String::from_utf8(name.transpose()?.unwrap_or_default())?;
        if piece.number == 5 && name == TABLE {
            from = inside.iter().find(|it| it.number == 9).map(|it| it.says.start);
        } else if piece.number != 1 || !OURS.contains(&name.as_str()) {
            rest.extend(read(&file, &piece.all)?);
        }
    }
    let from = from.ok_or("it is another model")?;
    let mut lines = Vec::new();
    put(1, LINES.as_bytes(), &mut lines);
    put(11, &lines, &mut rest);
    put(7, &rest, &mut before);
    Ok((before, Table { file, from }))
}
