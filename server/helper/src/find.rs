//! `raff-helper find <folder>` looks for words in the files. It takes one question per line and
//! answers each with one line.

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::ops::Range;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tantivy::collector::TopDocs;
use tantivy::query::{
    BooleanQuery, BoostQuery, FuzzyTermQuery, PhrasePrefixQuery, PhraseQuery, Query, TermQuery,
    TermSetQuery,
};
use tantivy::schema::{IndexRecordOption, Value};
use tantivy::{DocAddress, Index, IndexReader, ReloadPolicy, Searcher, TantivyDocument, Term};

use crate::Result;
use crate::documents::NEXT_PAGE;
use crate::index::{Fields, KEY};
use crate::pieces::{Piece, pieces};
use crate::words::{Word, words};

/// So many letters of the text are shown around the words.
const SHOWN: usize = 160;
/// So many words of a question count. With more of them, everybody else would have to wait.
const MOST_WORDS: usize = 20;
/// After so many questions it opens the index anew. Tantivy remembers every file that it ever opened,
/// also when it is long gone: 2 to 3 kB for every time that something was saved.
const FRESH: usize = 1000;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Question {
    Find(Wanted),
    /// What is written around the words in these files.
    Show {
        words: String,
        keys: Vec<String>,
    },
    /// All the text of a file, in pieces.
    Cut(String),
    /// What is written at these places of files.
    Begin(Vec<(String, usize)>),
}

/// Files in these drives with all these words, the best ones first.
#[derive(Deserialize)]
struct Wanted {
    words: String,
    drives: Vec<String>,
    /// Only these files, whatever drive they are in.
    #[serde(default)]
    only: Option<Vec<String>>,
    skip: usize,
    most: usize,
    /// One wrong letter in a longer word is forgiven.
    #[serde(default)]
    typos: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Found(Vec<String>),
    Shown(Vec<Place>),
    Cut(Vec<Piece>),
}

/// Where the words of a question are in a file.
#[derive(Default, Serialize)]
struct Place {
    /// Counted from 1, if it has more than one.
    page: Option<usize>,
    /// Every second piece is a word of the question.
    text: Vec<String>,
}

pub fn run(folder: &Path, questions: impl BufRead, mut out: impl Write) -> Result<()> {
    let mut find = None;
    for (number, question) in questions.lines().enumerate() {
        let question = serde_json::from_str(&question?)?;
        if number % FRESH == 0 {
            find = None;
        }
        if find.is_none() {
            // The other helper is about to make the first one. Until then there is nothing to find.
            find = Index::open_in_dir(folder).ok().map(Find::new).transpose()?;
        }
        let answer = match &find {
            Some(find) => find.answer(question)?,
            None => match question {
                Question::Find(_) => Answer::Found(vec![]),
                Question::Show { keys, .. } => {
                    Answer::Shown(keys.iter().map(|_| Place::default()).collect())
                }
                Question::Begin(places) => {
                    Answer::Shown(places.iter().map(|_| Place::default()).collect())
                }
                Question::Cut(_) => Answer::Cut(vec![]),
            },
        };
        serde_json::to_writer(&mut out, &answer)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}

struct Find {
    reader: IndexReader,
    fields: Fields,
}

impl Find {
    fn new(index: Index) -> Result<Self> {
        let fields = Fields::of(&index)?;
        // It keeps so many texts in the memory, and each can have two megabytes.
        let reader = index.reader_builder().doc_store_cache_num_blocks(2);
        let reader = reader.reload_policy(ReloadPolicy::Manual).try_into()?;
        Ok(Self { reader, fields })
    }

    fn answer(&self, question: Question) -> Result<Answer> {
        self.reader.reload()?; // what was saved a moment ago can be found
        let searcher = self.reader.searcher();
        Ok(match question {
            Question::Find(wanted) => Answer::Found(self.find(&searcher, &wanted)?),
            Question::Show { words, keys } => {
                let parts = parts(&words);
                let show = |key: &String| Ok(place(&self.text(&searcher, key)?, &parts));
                Answer::Shown(keys.iter().map(show).collect::<Result<_>>()?)
            }
            Question::Begin(places) => {
                let begin =
                    |(key, at): &(String, usize)| Ok(there(&self.text(&searcher, key)?, *at));
                Answer::Shown(places.iter().map(begin).collect::<Result<_>>()?)
            }
            Question::Cut(key) => Answer::Cut(pieces(&self.text(&searcher, &key)?)),
        })
    }

    fn find(&self, searcher: &Searcher, wanted: &Wanted) -> Result<Vec<String>> {
        let parts = parts(&wanted.words);
        if parts.is_empty() || wanted.most == 0 {
            return Ok(vec![]);
        }
        let mut all: Vec<Box<dyn Query>> =
            parts.iter().map(|part| self.query(part, wanted.typos)).collect();
        let (field, names) = match &wanted.only {
            Some(keys) => (self.fields.key, keys),
            None => (self.fields.drive, &wanted.drives),
        };
        let here = TermSetQuery::new(names.iter().map(|name| Term::from_field_text(field, name)));
        all.push(Box::new(BoostQuery::new(Box::new(here), 0.0)));
        let best = TopDocs::with_limit(wanted.most).and_offset(wanted.skip).order_by_score();
        let found = searcher.search(&BooleanQuery::intersection(all), &best)?;
        found.into_iter().map(|(_, at)| key(searcher, at)).collect()
    }

    fn query(&self, part: &Part, typos: bool) -> Box<dyn Query> {
        let term = |word: &String| Term::from_field_text(self.fields.text, word);
        match &part.words[..] {
            [word] if part.is_exact => {
                Box::new(TermQuery::new(term(word), IndexRecordOption::WithFreqs))
            }
            // The word itself is better than a longer one that begins like it.
            [word] => Box::new(BooleanQuery::union(vec![
                Box::new(TermQuery::new(term(word), IndexRecordOption::WithFreqs)),
                if typos && word.chars().count() > 4 {
                    Box::new(FuzzyTermQuery::new(term(word), 1, true))
                } else {
                    Box::new(FuzzyTermQuery::new_prefix(term(word), 0, true))
                },
            ])),
            words if part.is_exact => Box::new(PhraseQuery::new(words.iter().map(term).collect())),
            words => Box::new(PhrasePrefixQuery::new(words.iter().map(term).collect())),
        }
    }

    /// Nothing if it is not there.
    fn text(&self, searcher: &Searcher, key: &str) -> Result<String> {
        let key =
            TermQuery::new(Term::from_field_text(self.fields.key, key), IndexRecordOption::Basic);
        let found = searcher.search(&key, &TopDocs::with_limit(1).order_by_score())?;
        let Some((_, at)) = found.first() else { return Ok(String::new()) };
        let file: TantivyDocument = searcher.doc(*at)?;
        let text = file.get_first(self.fields.text).and_then(|text| text.as_str());
        Ok(text.unwrap_or_default().into())
    }
}

fn key(searcher: &Searcher, at: DocAddress) -> Result<String> {
    let keys = searcher.segment_reader(at.segment_ord).fast_fields().str(KEY)?.ok_or("no keys")?;
    let number = keys.term_ords(at.doc_id).next().ok_or("no key")?;
    let mut key = String::new();
    keys.ord_to_str(number, &mut key)?;
    Ok(key)
}

/// What has to stand side by side: one word, or several in quotes or without a space between them.
struct Part {
    words: Vec<String>,
    is_exact: bool,
}

fn parts(question: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut left = MOST_WORDS;
    // Between the first and the second quote, the third and the fourth, and so on.
    for (number, piece) in question.split(['"', '“', '”', '„', '«', '»']).enumerate() {
        let is_exact = number % 2 == 1;
        let side_by_side: Vec<&str> =
            if is_exact { vec![piece] } else { piece.split_whitespace().collect() };
        for piece in side_by_side {
            let words: Vec<_> = words(piece).take(left).map(|word| word.text).collect();
            left -= words.len();
            if !words.is_empty() {
                parts.push(Part { words, is_exact });
            }
        }
    }
    parts
}

/// The piece of the text with as many different words of the question as possible.
fn place(text: &str, parts: &[Part]) -> Place {
    if text.is_empty() {
        return Place::default();
    }
    let wanted: Vec<(&String, bool)> =
        parts.iter().flat_map(|part| part.words.iter().map(|word| (word, part.is_exact))).collect();
    // Which word of the question it is, if it is one.
    let which = |word: &Word| {
        let is = |(wanted, is_exact): &(&String, bool)| {
            word.text == **wanted || (!is_exact && word.text.starts_with(*wanted))
        };
        wanted.iter().position(is)
    };
    let (mut most, mut first) = (0, 0);
    let mut near: Vec<(usize, usize)> = Vec::new();
    for word in words(text) {
        let Some(number) = which(&word) else { continue };
        near.push((number, word.at.start));
        near.retain(|(_, start)| word.at.end - start < SHOWN);
        let different: HashSet<_> = near.iter().map(|(number, _)| number).collect();
        if different.len() > most {
            (most, first) = (different.len(), near.first().map_or(0, |(_, start)| *start));
        }
        if most == wanted.len() {
            break;
        }
    }
    let shown = around(text, first);
    let mut pieces = Vec::new();
    let mut at = shown.start;
    let part = text.get(shown.clone()).unwrap_or_default();
    for word in words(part).filter(|word| which(word).is_some()) {
        let (start, end) = (shown.start + word.at.start, shown.start + word.at.end);
        pieces.push(text.get(at..start).unwrap_or_default().to_owned());
        pieces.push(text.get(start..end).unwrap_or_default().to_owned());
        at = end;
    }
    pieces.push(text.get(at..shown.end).unwrap_or_default().to_owned());
    if shown.start > 0
        && let Some(first) = pieces.first_mut()
    {
        first.insert(0, '…');
    }
    if shown.end < text.len()
        && let Some(last) = pieces.last_mut()
    {
        last.push('…');
    }
    let clean = |piece: String| piece.replace(NEXT_PAGE, " ");
    Place { page: page(text, first), text: pieces.into_iter().map(clean).collect() }
}

/// Nothing if there is only one.
fn page(text: &str, at: usize) -> Option<usize> {
    let before = || text.bytes().take(at).filter(|byte| *byte == NEXT_PAGE as u8).count();
    text.contains(NEXT_PAGE).then(|| before() + 1)
}

/// What is written at this place.
fn there(text: &str, at: usize) -> Place {
    if text.is_empty() {
        return Place::default();
    }
    let at = text.floor_char_boundary(at);
    let to = around(text.get(at..).unwrap_or_default(), 0).end;
    let mut piece = text.get(at..at + to).unwrap_or_default().replace(NEXT_PAGE, " ");
    if at + to < text.len() {
        piece.push('…');
    }
    Place { page: page(text, at), text: vec![piece] }
}

/// From a little before this place, so the words also show in a narrow line. Only whole words.
fn around(text: &str, first: usize) -> Range<usize> {
    let from = text.floor_char_boundary(first.saturating_sub(SHOWN / 8));
    let from = if from == 0 {
        0
    } else {
        text.get(from..first).and_then(|s| s.find(' ')).map_or(first, |at| from + at + 1)
    };
    let to = text.floor_char_boundary(from + SHOWN);
    let to = if to == text.len() {
        to
    } else {
        text.get(from..to).and_then(|s| s.rfind(' ')).map_or(to, |at| from + at)
    };
    from..to
}
