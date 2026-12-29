//! `raff-helper find <folder>` looks for words in the files. It takes one question per line and
//! answers each with one line.

use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Write};
use std::ops::Range;
use std::path::Path;
use std::slice;

use serde::{Deserialize, Serialize};
use tantivy::collector::TopDocs;
use tantivy::query::{
    BooleanQuery, BoostQuery, FuzzyTermQuery, Occur, PhrasePrefixQuery, PhraseQuery, Query,
    TermQuery, TermSetQuery,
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
/// Words that stand further apart than this are not shown together.
const TOGETHER: usize = SHOWN * 3 / 4;
/// So many words of a question count. With more of them, everybody else would have to wait.
const MOST_WORDS: usize = 20;
/// So much more it counts when all words stand side by side.
const TOGETHER_COUNTS: f32 = 10.0;
/// Of so many of the best files it reads the text, and those with exactly what somebody typed go first.
const READ: usize = 200;
/// But not more text than this, or everybody else would have to wait.
const MOST_READ: usize = 8 * 1024 * 1024;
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
                let whole = whole(&words, &parts);
                let show = |key: &String| {
                    let text = self.text(&searcher, key)?;
                    let whole = whole.as_slice();
                    let has_whole = hits(&text, whole).any(|hit| hit.is_exact);
                    Ok(place(&text, if has_whole { whole } else { &parts }))
                };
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
        let mut all: Vec<_> = all.into_iter().map(|query| (Occur::Must, query)).collect();
        // Better if the words also stand side by side.
        if parts.len() > 1 {
            let words = parts.iter().flat_map(|part| &part.words);
            let words = words.map(|word| Term::from_field_text(self.fields.text, word)).collect();
            let together = BoostQuery::new(Box::new(PhraseQuery::new(words)), TOGETHER_COUNTS);
            all.push((Occur::Should, Box::new(together)));
        }
        let all = BooleanQuery::new(all);
        let best = |skip: usize, most: usize| -> Result<Vec<DocAddress>> {
            let best = TopDocs::with_limit(most).and_offset(skip).order_by_score();
            Ok(searcher.search(&all, &best)?.into_iter().map(|(_, at)| at).collect())
        };
        // The index knows the words, but not what stands between them, such as the "_" in "my_file".
        let whole = whole(&wanted.words, &parts);
        let signs: Vec<_> = parts.into_iter().filter(Part::has_signs).collect();
        let found = if signs.is_empty() && whole.is_none() || wanted.skip >= READ {
            best(wanted.skip, wanted.most)?
        } else {
            let mut found = best(0, READ.max(wanted.skip + wanted.most))?;
            let rest = found.split_off(READ.min(found.len()));
            self.exact_first(searcher, whole.as_slice(), &signs, &mut found)?;
            found.extend(rest);
            found.into_iter().skip(wanted.skip).take(wanted.most).collect()
        };
        found.into_iter().map(|at| key(searcher, at)).collect()
    }

    /// Those with all of it as it was typed go first, then those with all parts of it. Apart from that,
    /// all keep their order.
    fn exact_first(
        &self,
        searcher: &Searcher,
        whole: &[Part],
        parts: &[Part],
        files: &mut [DocAddress],
    ) -> Result<()> {
        let (mut exact, mut read) = (HashMap::new(), 0);
        for at in &*files {
            let text = self.text_at(searcher, *at)?;
            let has = |part| hits(&text, slice::from_ref(part)).any(|hit| hit.is_exact);
            if whole.iter().any(has) {
                exact.insert(*at, 0);
            } else if !parts.is_empty() && parts.iter().all(has) {
                exact.insert(*at, 1);
            }
            read += text.len();
            if read > MOST_READ {
                break;
            }
        }
        files.sort_by_key(|at| *exact.get(at).unwrap_or(&2));
        Ok(())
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
        self.text_at(searcher, *at)
    }

    fn text_at(&self, searcher: &Searcher, at: DocAddress) -> Result<String> {
        let file: TantivyDocument = searcher.doc(at)?;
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
    /// What stands before, between and after its words, such as the "_" in "my_file".
    signs: Vec<String>,
}

/// A place in a text with one of the parts.
struct Hit {
    /// Which one it is.
    part: usize,
    at: Range<usize>,
    /// Also the signs are the same.
    is_exact: bool,
}

impl Part {
    /// Is one word not all there is to look for?
    fn has_signs(&self) -> bool {
        self.words.len() > 1 || self.signs.iter().any(|it| !it.is_empty())
    }

    /// Where it stands if these are the last words so far, and if its signs are there too.
    fn place(&self, text: &str, last: &VecDeque<Word>) -> Option<(Range<usize>, bool)> {
        let from = last.len().checked_sub(self.words.len())?;
        let here = || last.iter().skip(from);
        let is_word = |(at, (word, wanted)): (usize, (&Word, &String))| {
            let may_go_on = !self.is_exact && at + 1 == self.words.len();
            word.text == *wanted || (may_go_on && word.text.starts_with(wanted.as_str()))
        };
        if !here().zip(&self.words).enumerate().all(is_word) {
            return None;
        }
        let (first, end) = (here().next()?.at.start, here().last()?.at.end);
        let [before, between @ .., after] = &self.signs[..] else { return None };
        let gaps = here().zip(here().skip(1)).map(|(one, next)| one.at.end..next.at.start);
        let is_exact = text.get(..first)?.ends_with(before.as_str())
            && text.get(end..)?.starts_with(after.as_str())
            && gaps
                .zip(between)
                .all(|(gap, sign)| text.get(gap).is_some_and(|gap| one_line(gap).eq(sign.chars())));
        Some((first..end, is_exact))
    }
}

/// A new line or a new page is only a space.
fn one_line(text: &str) -> impl Iterator<Item = char> {
    let mut was_space = false;
    text.chars().filter_map(move |letter| {
        let is_again = was_space && letter.is_whitespace();
        was_space = letter.is_whitespace();
        (!is_again).then_some(if was_space { ' ' } else { letter })
    })
}

fn parts(question: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut left = MOST_WORDS;
    // Between the first and the second quote, the third and the fourth, and so on.
    for (number, piece) in question.split(['"', '“', '”', '„', '«', '»']).enumerate() {
        let is_exact = number % 2 == 1;
        let side_by_side: Vec<&str> =
            if is_exact { vec![piece.trim()] } else { piece.split_whitespace().collect() };
        for piece in side_by_side {
            let (mut found, mut signs, mut at) = (Vec::new(), Vec::new(), 0);
            for word in words(piece).take(left) {
                signs.push(one_line(piece.get(at..word.at.start).unwrap_or_default()).collect());
                at = word.at.end;
                found.push(word.text);
            }
            left -= found.len();
            // If that was not all of it, what comes next does not count.
            let rest = if left > 0 { piece.get(at..).unwrap_or_default() } else { "" };
            signs.push(rest.into());
            if !found.is_empty() {
                parts.push(Part { words: found, is_exact, signs });
            }
        }
    }
    parts
}

/// All words as one part, if somebody typed several without quotes.
fn whole(question: &str, parts: &[Part]) -> Option<Part> {
    if parts.len() < 2 || parts.iter().any(|part| part.is_exact) {
        return None;
    }
    let whole = self::parts(&format!("\"{}\"", question.trim())).pop()?;
    // The last word may be half typed.
    Some(Part { is_exact: false, ..whole })
}

/// Every place with one of these parts.
fn hits<'a>(text: &'a str, parts: &'a [Part]) -> impl Iterator<Item = Hit> + use<'a> {
    let longest = parts.iter().map(|part| part.words.len()).max().unwrap_or_default();
    let mut last = VecDeque::with_capacity(longest + 1);
    words(text).flat_map(move |word| {
        last.push_back(word);
        if last.len() > longest {
            last.pop_front();
        }
        let one = |(part, it): (usize, &Part)| {
            it.place(text, &last).map(|(at, is_exact)| Hit { part, at, is_exact })
        };
        parts.iter().enumerate().filter_map(one).collect::<Vec<_>>()
    })
}

/// The piece of the text with as many different parts of the question as possible, and of these
/// the most with their signs.
fn place(text: &str, parts: &[Part]) -> Place {
    if text.is_empty() {
        return Place::default();
    }
    let (mut most, mut best) = ((0, 0), 0..0);
    let mut near: Vec<Hit> = Vec::new();
    for hit in hits(text, parts) {
        let end = hit.at.end;
        near.retain(|it| it.part != hit.part && end - it.at.start < TOGETHER);
        near.push(hit);
        let now = (near.len(), near.iter().filter(|it| it.is_exact).count());
        if now > most {
            (most, best) = (now, near.iter().map(|it| it.at.start).min().unwrap_or(end)..end);
        }
        if most == (parts.len(), parts.len()) {
            break;
        }
    }
    let shown = around(text, &best);
    let part = text.get(shown.clone()).unwrap_or_default();
    let mut found: Vec<_> = hits(part, parts).map(|hit| hit.at).collect();
    found.sort_by_key(|at| (at.start, Reverse(at.end)));
    let (mut pieces, mut at) = (Vec::new(), 0);
    for hit in found {
        if hit.start < at {
            continue; // it is in the one before
        }
        pieces.push(part.get(at..hit.start).unwrap_or_default().to_owned());
        at = hit.end;
        pieces.push(part.get(hit).unwrap_or_default().to_owned());
    }
    pieces.push(part.get(at..).unwrap_or_default().to_owned());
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
    Place { page: page(text, best.start), text: pieces.into_iter().map(clean).collect() }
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
    let to = around(text.get(at..).unwrap_or_default(), &(0..0)).end;
    let mut piece = text.get(at..at + to).unwrap_or_default().replace(NEXT_PAGE, " ");
    if at + to < text.len() {
        piece.push('…');
    }
    Place { page: page(text, at), text: vec![piece] }
}

/// From a little before this place, so it also shows in a narrow line, and all of it. Only whole
/// words.
fn around(text: &str, place: &Range<usize>) -> Range<usize> {
    let first = place.start;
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
    from..to.max(place.end)
}
