//! What all files are about. One helper keeps it and finds files by it: the model that it needs for
//! both is too large to have it twice.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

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

/// Which index it is, and which process has it. If another process answers, whatever was not saved
/// before is gone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Kept {
    pub name: String,
    pub process: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Kept(Kept),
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

    /// Some pieces of a file. The first ones replace what was known about it.
    pub async fn add(
        &self,
        drive: &str,
        hash: &[u8],
        pieces: &[Piece],
        is_first: bool,
    ) -> io::Result<Kept> {
        let key = key(drive, hash);
        let add = json!({ "key": key, "drive": drive, "pieces": pieces, "is_first": is_first });
        self.keep(json!({ "add": add })).await
    }

    /// Now it can be found, and survives everything.
    pub async fn save(&self) -> io::Result<Kept> {
        self.keep(json!("save")).await
    }

    pub async fn remove(&self, keys: &[String]) -> io::Result<()> {
        let removed = self.keep(json!({ "remove": { "keys": keys } })).await?;
        if self.save().await? == removed { Ok(()) } else { Err(io::Error::other("it died")) }
    }

    pub async fn find(&self, wanted: &Wanted<'_>) -> io::Result<Vec<Near>> {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        match self.ask(json!({ "find": wanted })).await? {
            Answer::Found(near) => Ok(near),
            Answer::Kept(_) => Err(other()),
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
            Answer::Found(_) => Err(other()),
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
