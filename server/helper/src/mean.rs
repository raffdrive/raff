//! `raff-helper mean <model> <folder>` keeps what every file is about, and finds files by that. It
//! takes one task per line and answers each with one line. Only one of them runs at a time.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::Arc;
use std::thread;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use rten::ThreadPool;
use serde::{Deserialize, Serialize};
use tantivy::collector::{Collector, DocSetCollector, SegmentCollector};
use tantivy::columnar::{Column, StrColumn};
use tantivy::query::TermSetQuery;
use tantivy::schema::{FAST, Field, STRING, Schema};
use tantivy::{DocId, IndexReader, IndexWriter, Score, SegmentReader, TantivyError, Term, doc};

use crate::index::{self, KEY};
use crate::meaning::{BYTES, Meaning, Question, WORDS};
use crate::model::{Meanings, NAME, NUMBERS};
use crate::{Result, limits};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Task {
    /// Which index is this? A new one has another name, so the server knows that it is empty.
    Name,
    /// What are these pieces of a text about?
    About(Vec<Piece>),
    /// What these files are about. It replaces what was there under their keys, survives everything
    /// from now on, and can be found.
    Put(Vec<File>),
    /// These are gone at once, and for ever.
    Remove {
        keys: Vec<String>,
    },
    Find(Wanted),
}

#[derive(Deserialize)]
struct Piece {
    /// Where it begins in the text, in bytes.
    at: u32,
    text: String,
}

#[derive(Deserialize)]
struct File {
    key: String,
    drive: String,
    /// All answers to [`Task::About`], one after the other.
    about: String,
}

/// Files in these drives that are about this, the nearest ones first.
#[derive(Deserialize)]
struct Wanted {
    about: About,
    drives: Vec<String>,
    /// Only these files, whatever drive they are in.
    #[serde(default)]
    only: Option<Vec<String>>,
    most: usize,
    /// From 0, nothing in common, to 1, the same.
    least: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum About {
    Text(String),
    /// The same as the file with this key.
    File(String),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Answer<'a> {
    Kept {
        name: &'a str,
        model: &'a str,
    },
    /// For each piece where it begins, in 4 bytes, and the bytes of its [`Meaning`], as base64.
    About(String),
    Found(Vec<Near>),
}

#[derive(Serialize)]
struct Near {
    key: String,
    /// The piece of its text that is the nearest.
    at: u64,
    near: f32,
}

/// How a piece of a file is kept: which one, whose, where it is, and what it is about.
#[derive(Clone, Copy)]
struct Fields {
    key: Field,
    drive: Field,
    at: Field,
    about: Field,
}

const AT: &str = "at";

impl Fields {
    fn new() -> (Self, Schema) {
        let mut schema = Schema::builder();
        let key = schema.add_text_field(KEY, STRING | FAST);
        let drive = schema.add_text_field("drive", STRING);
        let at = schema.add_u64_field(AT, FAST);
        let about = schema.add_u64_field(NAME, FAST);
        (Self { key, drive, at, about }, schema.build())
    }
}

pub fn run(model: &Path, folder: &Path, tasks: impl BufRead, mut out: impl Write) -> Result<()> {
    let _alone = index::alone(folder)?;
    let (fields, schema) = Fields::new();
    let (writer, name) = index::open(folder, schema)?;
    let mut index = writer.index().clone();
    index.set_multithread_executor(2)?;
    let reader = index.reader()?;
    // Whoever asks does not wait for others. Reading new files does.
    let quick = Arc::new(ThreadPool::with_num_threads(2));
    // It gets half of a small computer, and with more than four threads it is not faster.
    let threads = (thread::available_parallelism()?.get() / 2).clamp(1, 4);
    let slow = thread::spawn(move || {
        limits::not_in_a_hurry().map_err(|it| it.to_string())?;
        Ok::<_, String>(Arc::new(ThreadPool::with_num_threads(threads)))
    });
    let slow = slow.join().map_err(|_| "no thread")??;
    let mut all = All { model, meanings: None, fields, writer, reader, quick, slow };
    for task in tasks.lines() {
        let answer = match serde_json::from_str(&task?)? {
            Task::Find(wanted) => Answer::Found(all.find(&wanted)?),
            Task::About(pieces) => Answer::About(BASE64_STANDARD.encode(all.about(pieces)?)),
            task => {
                all.keep(task, &name)?;
                Answer::Kept { name: &name, model: NAME }
            }
        };
        serde_json::to_writer(&mut out, &answer)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    index::save(&mut all.writer, &name)?;
    Ok(all.writer.wait_merging_threads()?)
}

struct All<'a> {
    model: &'a Path,
    /// It takes a moment to read it, and not every task needs it.
    meanings: Option<Meanings>,
    fields: Fields,
    writer: IndexWriter,
    reader: IndexReader,
    quick: Arc<ThreadPool>,
    slow: Arc<ThreadPool>,
}

impl All<'_> {
    fn meaning(&mut self, text: &str, is_quick: bool) -> Result<Option<Meaning>> {
        let meanings = match &mut self.meanings {
            Some(meanings) => meanings,
            none => none.insert(Meanings::open(self.model)?),
        };
        let threads = if is_quick { &self.quick } else { &self.slow };
        Ok(meanings.of(text, threads)?.map(|numbers| Meaning::of(&numbers)))
    }

    fn about(&mut self, pieces: Vec<Piece>) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        for Piece { at, text } in pieces {
            let Some(about) = self.meaning(&text, false)? else { continue };
            all.extend(at.to_le_bytes());
            all.extend(about.bytes());
        }
        Ok(all)
    }

    fn keep(&mut self, task: Task, name: &str) -> Result<()> {
        match task {
            Task::Put(files) => {
                for File { key, drive, about } in files {
                    self.remove(&key);
                    let about = BASE64_STANDARD.decode(about)?;
                    for piece in about.as_chunks::<{ 4 + BYTES }>().0 {
                        self.add(&key, &drive, piece)?;
                    }
                }
            }
            Task::Remove { keys } => keys.iter().for_each(|key| self.remove(key)),
            Task::Name | Task::About(_) | Task::Find(_) => return Ok(()),
        }
        index::save(&mut self.writer, name)
    }

    fn add(&self, key: &str, drive: &str, piece: &[u8; 4 + BYTES]) -> Result<()> {
        let (Some((at, _)), Some((_, about))) =
            (piece.split_first_chunk(), piece.split_last_chunk())
        else {
            return Ok(());
        };
        let (fields, at) = (self.fields, u64::from(u32::from_le_bytes(*at)));
        let mut piece = doc!(fields.key => key, fields.drive => drive, fields.at => at);
        for word in Meaning::from_bytes(about).0 {
            piece.add_u64(fields.about, word);
        }
        self.writer.add_document(piece)?;
        Ok(())
    }

    fn remove(&self, key: &str) {
        self.writer.delete_term(Term::from_field_text(self.fields.key, key));
    }

    fn find(&mut self, wanted: &Wanted) -> Result<Vec<Near>> {
        self.reader.reload()?; // what was saved a moment ago can be found
        let about = match &wanted.about {
            About::Text(text) => self.meaning(text, true)?,
            About::File(key) => self.whole(key)?,
        };
        let Some(about) = about else { return Ok(vec![]) };
        let (field, names) = match &wanted.only {
            Some(keys) => (self.fields.key, keys),
            None => (self.fields.drive, &wanted.drives),
        };
        let here = TermSetQuery::new(names.iter().map(|name| Term::from_field_text(field, name)));
        let nearest =
            Nearest { about: Question::new(&about), least: wanted.least, most: wanted.most };
        Ok(self.reader.searcher().search(&here, &nearest)?)
    }

    /// What all pieces of a file are about together.
    fn whole(&self, key: &str) -> Result<Option<Meaning>> {
        let searcher = self.reader.searcher();
        let key = TermSetQuery::new([Term::from_field_text(self.fields.key, key)]);
        let mut sum = [0.0; NUMBERS];
        for piece in searcher.search(&key, &DocSetCollector)? {
            let about = searcher.segment_reader(piece.segment_ord).fast_fields().u64(NAME)?;
            for (sum, one) in sum.iter_mut().zip(meaning_in(&about, piece.doc_id).numbers()) {
                *sum += f32::from(one);
            }
        }
        Ok(sum.iter().any(|it| *it != 0.0).then(|| Meaning::of(&sum)))
    }
}

/// Every piece has the same number of words, so they all stand in one row.
fn meaning_in(about: &Column<u64>, piece: DocId) -> Meaning {
    let mut words = [0; WORDS];
    about.values.get_range(u64::from(piece) * WORDS as u64, &mut words);
    Meaning(words)
}

/// Compares a question with every piece, and keeps the nearest piece of each file.
struct Nearest {
    about: Question,
    least: f32,
    most: usize,
}

struct NearestHere {
    about: Question,
    least: f32,
    most: usize,
    pieces: Column<u64>,
    at: Column<u64>,
    keys: StrColumn,
    /// The files by their number, each with its nearest piece.
    found: HashMap<u64, (f32, DocId)>,
}

impl Collector for Nearest {
    type Fruit = Vec<Near>;
    type Child = NearestHere;

    fn for_segment(&self, _: u32, segment: &SegmentReader) -> tantivy::Result<NearestHere> {
        let fast = segment.fast_fields();
        let keys = fast.str(KEY)?.ok_or(TantivyError::InternalError("no keys".into()))?;
        Ok(NearestHere {
            about: self.about,
            least: self.least,
            most: self.most,
            pieces: fast.u64(NAME)?,
            at: fast.u64(AT)?,
            keys,
            found: HashMap::new(),
        })
    }

    fn requires_scoring(&self) -> bool {
        false
    }

    fn merge_fruits(&self, found: Vec<tantivy::Result<Vec<Near>>>) -> tantivy::Result<Vec<Near>> {
        // The pieces of a long file can be in several parts of the index.
        let mut files: HashMap<String, Near> = HashMap::new();
        for near in found.into_iter().collect::<tantivy::Result<Vec<_>>>()?.into_iter().flatten() {
            match files.get_mut(&near.key) {
                Some(known) if known.near >= near.near => {}
                Some(known) => *known = near,
                None => drop(files.insert(near.key.clone(), near)),
            }
        }
        let mut files: Vec<_> = files.into_values().collect();
        files.sort_by(|a, b| b.near.total_cmp(&a.near).then_with(|| a.key.cmp(&b.key)));
        files.truncate(self.most);
        Ok(files)
    }
}

impl SegmentCollector for NearestHere {
    type Fruit = tantivy::Result<Vec<Near>>;

    fn collect(&mut self, piece: DocId, _: Score) {
        let near = self.about.near(&meaning_in(&self.pieces, piece));
        if near < self.least {
            return;
        }
        let Some(file) = self.keys.term_ords(piece).next() else { return };
        let best = self.found.entry(file).or_insert((near, piece));
        if near > best.0 {
            *best = (near, piece);
        }
    }

    fn harvest(self) -> Self::Fruit {
        let mut found: Vec<_> = self.found.into_iter().collect();
        found.sort_unstable_by(|(_, (a, _)), (_, (b, _))| b.total_cmp(a));
        found.truncate(self.most);
        let near = |(file, (near, piece))| {
            let mut key = String::new();
            self.keys.ord_to_str(file, &mut key)?;
            Ok(Near { key, at: self.at.first(piece).unwrap_or_default(), near })
        };
        found.into_iter().map(near).collect()
    }
}
