//! `raff-helper index <folder>` keeps the words of all files, in a folder of its own. It takes one
//! task per line and answers each with one line. Only one of them runs at a time.

use std::fs::{File, TryLockError};
use std::io::{BufRead, Write};
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tantivy::indexer::{IndexWriterOptions, LogMergePolicy};
use tantivy::schema::{
    FAST, Field, IndexRecordOption, STRING, Schema, TextFieldIndexing, TextOptions,
};
use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use tantivy::{Directory, Index, IndexWriter, TantivyDocument, Term, doc};

use crate::Result;
use crate::words::{Word, words};

const MEGABYTES: usize = 1024 * 1024;
/// Whoever holds this file is the only one.
const LOCK: &str = "lock";
/// So much text may wait for its words to be kept. A second thread does that, and it is slower than
/// whoever brings the texts.
const WAITING: usize = 16 * MEGABYTES;
pub const KEY: &str = "key";

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Task {
    /// Which index is this? A new one has another name, so the server knows that it is empty.
    Name,
    /// The words of one file. It replaces what was there under this key.
    Add {
        key: String,
        drive: String,
        text: String,
    },
    Remove {
        keys: Vec<String>,
    },
    /// From now on it survives everything, and can be found.
    Save,
}

#[derive(Serialize)]
struct Answer<'a> {
    name: &'a str,
}

/// How a file is kept: which one, whose, and all its words.
#[derive(Clone, Copy)]
pub struct Fields {
    pub key: Field,
    pub drive: Field,
    pub text: Field,
}

impl Fields {
    fn schema() -> Schema {
        let mut schema = Schema::builder();
        // In a table of its own, so finding a file does not load its text.
        schema.add_text_field(KEY, STRING | FAST);
        schema.add_text_field("drive", STRING);
        // With the place of every word, to find them side by side. The text too, to show it.
        let words = TextFieldIndexing::default()
            .set_tokenizer("words")
            .set_index_option(IndexRecordOption::WithFreqsAndPositions);
        let text = TextOptions::default().set_indexing_options(words).set_stored();
        schema.add_text_field("text", text);
        schema.build()
    }

    pub fn of(index: &Index) -> Result<Self> {
        index.tokenizers().register("words", Words);
        let field = |name| index.schema().get_field(name);
        Ok(Self { key: field(KEY)?, drive: field("drive")?, text: field("text")? })
    }
}

pub fn run(folder: &Path, tasks: impl BufRead, mut out: impl Write) -> Result<()> {
    let _alone = alone(folder)?;
    let (mut writer, name) = open(folder, Fields::schema())?;
    let fields = Fields::of(writer.index())?;
    let mut waiting = 0;
    for task in tasks.lines() {
        match serde_json::from_str(&task?)? {
            Task::Name => {}
            Task::Add { key, drive, text } => {
                if waiting + text.len() > WAITING {
                    save(&mut writer, &name)?;
                    waiting = 0;
                }
                waiting += text.len();
                writer.delete_term(Term::from_field_text(fields.key, &key));
                let Fields { key: k, drive: d, text: t } = fields;
                writer.add_document(doc!(k => key, d => drive, t => text))?;
            }
            Task::Remove { keys } => {
                for key in keys {
                    writer.delete_term(Term::from_field_text(fields.key, &key));
                }
            }
            Task::Save => {
                save(&mut writer, &name)?;
                waiting = 0;
            }
        }
        serde_json::to_writer(&mut out, &Answer { name: &name })?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    save(&mut writer, &name)?;
    Ok(writer.wait_merging_threads()?)
}

/// After a crash of the server, the one before can still be busy with its last task. Until it ends,
/// nobody else even looks into the folder.
pub fn alone(folder: &Path) -> Result<File> {
    let lock = File::create(folder.join(LOCK))?;
    for _ in 0..200 {
        match lock.try_lock() {
            Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(50)),
            other => return Ok(other.map(|()| lock)?),
        }
    }
    Err("another one is still running".into())
}

/// If there is none, or if this program cannot read it, a new and empty one is made. Everything in
/// it can be read again from the files.
pub fn open(folder: &Path, schema: Schema) -> Result<(IndexWriter, String)> {
    if let Ok(index) = Index::open_in_dir(folder)
        && index.schema() == schema
        && let Some(name) = index.load_metas()?.payload
        && index.reader().is_ok()
    // all its files are there
    {
        return Ok((writer(&index)?, name));
    }
    for old in std::fs::read_dir(folder)? {
        let old = old?;
        if old.file_name() != LOCK {
            std::fs::remove_file(old.path())?;
        }
    }
    let index = Index::create_in_dir(folder, schema)?;
    let mut writer = writer(&index)?;
    let mut name = [0; 16];
    getrandom::fill(&mut name)?;
    let name = format!("{:032x}", u128::from_be_bytes(name));
    save(&mut writer, &name)?;
    Ok((writer, name))
}

fn writer(index: &Index) -> Result<IndexWriter> {
    // Little memory instead of speed: reading the files takes much longer anyway.
    let options = IndexWriterOptions::builder()
        .num_worker_threads(1)
        .num_merge_threads(1)
        .memory_budget_per_thread(20 * MEGABYTES)
        .build();
    let writer: IndexWriter<TantivyDocument> = index.writer_with_options(options)?;
    // Removed words are really gone after a while, and not only hidden.
    let mut merging = LogMergePolicy::default();
    merging.set_del_docs_ratio_before_merge(0.2);
    writer.set_merge_policy(Box::new(merging));
    Ok(writer)
}

pub fn save(writer: &mut IndexWriter, name: &str) -> Result<()> {
    let mut commit = writer.prepare_commit()?;
    commit.set_payload(name);
    commit.commit()?;
    // Tantivy puts the new list of its files in place and does not wait for it. After a power cut
    // the old one would be back, without the newest words.
    Ok(writer.index().directory().sync_directory()?)
}

#[derive(Clone)]
struct Words;

struct Stream<'a> {
    words: Box<dyn Iterator<Item = Word> + Send + 'a>,
    now: Token,
}

impl Tokenizer for Words {
    type TokenStream<'a> = Stream<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> Stream<'a> {
        Stream { words: Box::new(words(text)), now: Token::default() }
    }
}

impl TokenStream for Stream<'_> {
    fn advance(&mut self) -> bool {
        let Some(Word { at, text }) = self.words.next() else { return false };
        let position = self.now.position.wrapping_add(1); // the first one is 0
        self.now =
            Token { offset_from: at.start, offset_to: at.end, position, text, position_length: 1 };
        true
    }

    fn token(&self) -> &Token {
        &self.now
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.now
    }
}
