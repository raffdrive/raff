//! The words of all files. Two helpers know them: one keeps them, the other one finds them.

use std::io;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::disk::hex;
use crate::helper::{Helper, PATIENCE, Talk};

#[derive(Debug)]
pub struct Search {
    keeps: Talk,
    finds: Talk,
}

/// One file in it: the bytes, and in which drive.
pub fn key(drive: &str, hash: &[u8]) -> String {
    format!("{drive}-{}", hex(hash))
}

/// Files in these drives that have all these words. The best ones come first.
#[derive(Default, Serialize)]
pub struct Wanted<'a> {
    pub words: &'a str,
    pub drives: &'a [String],
    /// Only these files, whatever drive they are in.
    pub only: Option<&'a [String]>,
    pub skip: usize,
    pub most: usize,
    /// One wrong letter in a longer word is forgiven.
    pub typos: bool,
}

#[derive(Deserialize)]
struct Kept {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Found(Vec<String>),
    Shown(Vec<Place>),
    Cut(Vec<Piece>),
}

/// A part of a long text that is about one thing, as far as that is possible.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Piece {
    /// Where it begins, in bytes.
    pub at: usize,
    pub text: String,
}

/// Where the words are in a file.
#[derive(Debug, Default, Deserialize)]
pub struct Place {
    /// Counted from 1, if it has more than one.
    pub page: Option<u32>,
    /// What is written around the words. Every second piece is one of them.
    pub text: Vec<String>,
}

impl Search {
    pub fn new(helper: &Helper, folder: &Path) -> Self {
        Self {
            keeps: helper.talk("index", vec![folder.into()], PATIENCE),
            finds: helper.talk("find", vec![folder.into()], Duration::from_secs(10)),
        }
    }

    /// Another name means another and empty index, because the old one is gone or damaged. After an
    /// error in any of these, whatever was not saved is gone. Then all of them fail until somebody
    /// asks for the name, and begins again.
    pub async fn name(&self) -> io::Result<String> {
        self.keeps.go_on().await;
        self.keep(json!("name")).await
    }

    pub async fn add(&self, drive: &str, hash: &[u8], text: &str) -> io::Result<()> {
        let add = json!({ "key": key(drive, hash), "drive": drive, "text": text });
        self.keep(json!({ "add": add })).await.map(drop)
    }

    pub async fn remove(&self, keys: &[String]) -> io::Result<()> {
        self.keep(json!({ "remove": { "keys": keys } })).await.map(drop)
    }

    /// Now it can be found, and survives everything.
    pub async fn save(&self) -> io::Result<()> {
        self.keep(json!("save")).await.map(drop)
    }

    /// Nothing more to keep for now, so its memory is free for others.
    pub async fn rest(&self) {
        self.keeps.end().await;
    }

    async fn keep(&self, task: Value) -> io::Result<String> {
        self.keeps.ask::<Kept>(&task).await.map(|kept| kept.name)
    }

    pub async fn find(&self, wanted: &Wanted<'_>) -> io::Result<Vec<String>> {
        match self.question(json!({ "find": wanted })).await? {
            Answer::Found(keys) => Ok(keys),
            _ => Err(other()),
        }
    }

    /// Where these words are, in each of the files.
    pub async fn show(&self, words: &str, keys: &[String]) -> io::Result<Vec<Place>> {
        match self.question(json!({ "show": { "words": words, "keys": keys } })).await? {
            Answer::Shown(texts) if texts.len() == keys.len() => Ok(texts),
            _ => Err(other()),
        }
    }

    /// What is written at these places: the key of a file, and where in its text.
    pub async fn begin(&self, places: &[(String, usize)]) -> io::Result<Vec<Place>> {
        match self.question(json!({ "begin": places })).await? {
            Answer::Shown(texts) if texts.len() == places.len() => Ok(texts),
            _ => Err(other()),
        }
    }

    /// All the text of a file, in pieces.
    pub async fn cut(&self, key: &str) -> io::Result<Vec<Piece>> {
        match self.question(json!({ "cut": key })).await? {
            Answer::Cut(pieces) => Ok(pieces),
            _ => Err(other()),
        }
    }

    async fn question(&self, question: Value) -> io::Result<Answer> {
        match self.finds.ask(&question).await {
            // It died some time ago, and nobody noticed. If it took too long, it would do so again.
            Err(error) if error.kind() != io::ErrorKind::TimedOut => {
                self.finds.go_on().await;
                self.finds.ask(&question).await
            }
            answer => answer,
        }
    }
}

pub(crate) fn other() -> io::Error {
    io::Error::other("an answer to another question")
}
