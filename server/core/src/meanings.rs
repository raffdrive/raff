//! What all files are about. One helper keeps it and finds files by it: the model that it needs for
//! both is too large to have it twice.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::helper::{Helper, PATIENCE, Talk};
use crate::search::{Piece, key, other};

#[derive(Debug)]
pub struct Meanings {
    talk: Arc<Talk>,
    /// When somebody asked the last time.
    asked: Mutex<Option<Instant>>,
}

/// What a question is about.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum About {
    Text(String),
    /// The same as the file with this key.
    File(String),
}

/// Files in these drives that are about this, the nearest ones first.
#[derive(Serialize)]
pub struct Wanted<'a> {
    pub about: &'a About,
    pub drives: &'a [String],
    /// Only these files, whatever drive they are in.
    pub only: Option<&'a [String]>,
    pub most: usize,
    /// From 0, nothing in common, to 1, the same.
    pub least: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Near {
    pub key: String,
    /// Where in its text the nearest piece begins.
    pub at: usize,
    pub near: f32,
}

/// Which index it is, and which model says what the files are about.
#[derive(Debug, Clone, Deserialize)]
pub struct Kept {
    pub name: String,
    pub model: String,
}

/// What one file is about, as [`Meanings::about`] said it.
#[derive(Debug, Serialize)]
pub struct Known {
    pub key: String,
    drive: String,
    about: String,
}

impl Known {
    pub fn new(drive: &str, hash: &[u8], about: &[u8]) -> Self {
        let key = key(drive, hash);
        Self { key, drive: drive.into(), about: BASE64_STANDARD.encode(about) }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Kept(Kept),
    About(String),
    Found(Vec<Near>),
}

impl Meanings {
    pub fn new(helper: &Helper, model: PathBuf, folder: PathBuf) -> Self {
        let talk = Arc::new(helper.talk("mean", vec![model, folder], PATIENCE));
        Self { talk, asked: Mutex::default() }
    }

    pub async fn name(&self) -> io::Result<Kept> {
        self.keep(json!("name")).await
    }

    /// What some pieces of a file are about. For a longer file, one answer comes after the other. Only
    /// the model that said it understands it.
    pub async fn about(&self, pieces: &[Piece]) -> io::Result<Vec<u8>> {
        match self.ask(json!({ "about": pieces })).await? {
            Answer::About(about) => BASE64_STANDARD.decode(about).map_err(io::Error::other),
            _ => Err(other()),
        }
    }

    /// Now these can be found. It replaces what was known about them.
    pub async fn put(&self, files: &[Known]) -> io::Result<()> {
        self.keep(json!({ "put": files })).await.map(drop)
    }

    /// They are gone for ever.
    pub async fn remove(&self, keys: &[String]) -> io::Result<()> {
        self.keep(json!({ "remove": { "keys": keys } })).await.map(drop)
    }

    pub async fn find(&self, wanted: &Wanted<'_>) -> io::Result<Vec<Near>> {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        match self.ask(json!({ "find": wanted })).await? {
            Answer::Found(near) => Ok(near),
            _ => Err(other()),
        }
    }

    /// If nobody asked for so long, its memory is free for others. The next question starts it again.
    pub async fn rest(&self, quiet: Duration) {
        let asked = *self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        if asked.is_none_or(|asked| asked.elapsed() > quiet) {
            self.talk.end().await;
        }
    }

    async fn keep(&self, task: Value) -> io::Result<Kept> {
        match self.ask(task).await? {
            Answer::Kept(kept) => Ok(kept),
            _ => Err(other()),
        }
    }

    /// Somebody who types on does not wait for this answer any more. It still comes: to stop in the
    /// middle would end the helper, and starting it takes much longer than the answer.
    async fn ask(&self, task: Value) -> io::Result<Answer> {
        let talk = Arc::clone(&self.talk);
        let answer = tokio::spawn(async move {
            match talk.ask(&task).await {
                // It died some time ago, and nobody noticed. If it took too long, it would do so again.
                Err(error) => {
                    talk.go_on().await;
                    if error.kind() == io::ErrorKind::TimedOut {
                        Err(error)
                    } else {
                        talk.ask(&task).await
                    }
                }
                answer => answer,
            }
        });
        answer.await.map_err(io::Error::other)?
    }
}
