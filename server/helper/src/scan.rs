//! Reads what is written in a picture: a letter that was scanned, a receipt, a sign in a photo. It is
//! not in a hurry, and one page after the other.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hayro::hayro_syntax::Pdf;
use image::{RgbImage, imageops};
use rten::ThreadPool;

use crate::Result;
use crate::documents::{self, Found, NEXT_PAGE};
use crate::letters::{Reader, Reading};
use crate::lines::{Finder, Line};
use crate::pictures::{self, LARGE};
use crate::read::{Kind, Part, kind_of, send};

/// Whatever takes longer ends here, and what was read counts.
const LONG: Duration = Duration::from_mins(4);
/// So sure it has to be, or somebody else may read it better.
const SURE: f32 = 0.93;
/// If it is less sure of a long line, the page may lie on its head.
const CLEAR: f32 = 0.9;
/// Less than this is only guessed: leaves and stones can look like letters.
const GUESSED: f32 = 0.7;
/// After so many lines that nobody else read better, nobody else is asked any more.
const ASKED: u32 = 5;

pub struct Eyes {
    finder: Finder,
    /// The first one reads most of the world. The others know what it does not.
    first: Reader,
    others: [Reader; 2],
    threads: Arc<ThreadPool>,
    began: Instant,
}

impl Eyes {
    pub fn open(folder: &Path) -> Result<Self> {
        Ok(Self {
            finder: Finder::open(&folder.join("lines.onnx"))?,
            first: Reader::open(folder, "latin")?,
            others: [Reader::open(folder, "arabic")?, Reader::open(folder, "cyrillic")?],
            threads: Arc::new(ThreadPool::with_num_threads(1)),
            began: Instant::now(),
        })
    }

    /// All words in this file. It says nothing if there are none, or if it is something else.
    pub fn scan(&self, file: &File, mut out: impl Write) -> Result<()> {
        let mut found = Found::of_pages();
        let done = match kind_of(file)? {
            Kind::Pdf => self.pages(file, &mut found),
            Kind::Photo(format) => {
                self.page(pictures::photo(file, format)?.0.into_rgb8(), &mut found)
            }
            Kind::Heic => self.page(pictures::heic(file, LARGE)?.0.into_rgb8(), &mut found),
            _ => Ok(()),
        };
        let text = found.text();
        if text.chars().any(|letter| letter != NEXT_PAGE) {
            send(&mut out, Part::Text, text.as_bytes())?;
        }
        // Nobody has to know why: it has a small picture and can be opened.
        match done {
            Ok(()) => send(out, Part::End, &[]),
            Err(error) => send(out, Part::Failed, error.to_string().as_bytes()),
        }
    }

    fn pages(&self, file: &File, found: &mut Found) -> Result<()> {
        let pdf = Pdf::new(documents::whole(file)?).map_err(|e| format!("{e:?}"))?;
        for (number, page) in pdf.pages().iter().enumerate() {
            if number > 0 {
                write!(found, "{NEXT_PAGE}")?;
            }
            // One page that cannot be drawn says nothing about the others.
            if let Ok(page) = pictures::draw(page, LARGE) {
                self.page(page.0.into_rgb8(), found)?;
            }
            if self.began.elapsed() > LONG {
                break;
            }
        }
        Ok(())
    }

    /// Whoever scans a page can lay it on its side, or on its head.
    fn page(&self, mut page: RgbImage, found: &mut Found) -> Result<()> {
        let mut lines = self.finder.find(&page, &self.threads)?;
        let long: Vec<_> = lines.iter().filter(|line| line.length > 3.0 * line.height).collect();
        let is_on_its_side = long.iter().filter(|line| line.is_upright()).count() * 2 > long.len();
        if is_on_its_side {
            page = imageops::rotate90(&page);
            lines = self.finder.find(&page, &self.threads)?;
        }
        lines.sort_by(|one, other| one.length.total_cmp(&other.length).reverse());
        let mut read = self.lines(&page, &lines, false)?;
        // Its longest lines say which way is up.
        let some = lines.get(..3).unwrap_or(&lines);
        let good = |read: &[Reading]| read.iter().take(3).map(|line| line.good).sum::<f32>();
        let is_strange = is_on_its_side || read.iter().take(3).any(|line| line.sure < CLEAR);
        if is_strange && good(&self.lines(&page, some, true)?) > good(&read) {
            page = imageops::rotate180(&page);
            lines = self.finder.find(&page, &self.threads)?;
            read = self.lines(&page, &lines, false)?;
        }
        let mut read: Vec<_> = lines.iter().zip(read).collect();
        read.sort_by(|(one, _), (other, _)| one.top().total_cmp(&other.top()));
        for (_, line) in read.iter().filter(|(_, line)| line.sure > GUESSED) {
            writeln!(found, "{}", line.text.replace(NEXT_PAGE, " "))?;
        }
        Ok(())
    }

    fn lines(&self, page: &RgbImage, lines: &[Line], is_turned: bool) -> Result<Vec<Reading>> {
        let cut = |line: &Line, wider| {
            let line = line.cut(page, wider);
            if is_turned { imageops::rotate180(&line) } else { line }
        };
        let mut read = Vec::new();
        let mut in_vain = 0;
        for line in lines.iter().take_while(|_| self.began.elapsed() < LONG) {
            let mut best = self.first.read(&cut(line, 1.0), &self.threads)?;
            // It leaves out what it does not know, and is very sure of the few letters that are left.
            #[allow(clippy::cast_precision_loss, reason = "a line has a few hundred letters")]
            let is_short = (best.letters as f32) < 0.8 * line.length / line.height;
            if (best.sure < SURE || is_short) && in_vain < ASKED {
                in_vain += 1;
                for other in &self.others {
                    let other = other.read(&cut(line, other.wider()), &self.threads)?;
                    if other.good > best.good {
                        (best, in_vain) = (other, 0);
                    }
                }
            }
            read.push(best);
        }
        Ok(read)
    }
}
