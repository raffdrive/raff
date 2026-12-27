//! Talks to the helper, the program that looks inside files. It can die or hang at any moment, and
//! nothing it says is trusted: it is only shown.

use std::fs::File;
use std::io::{self, ErrorKind::NotConnected};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use rustix::process::Signal;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use tokio::time::timeout;

/// It gives up by itself after 20 seconds of work. A slow disk can make it longer.
pub const PATIENCE: Duration = Duration::from_mins(2);
/// More than the longest text and the largest picture together. It never says more at once.
const MOST: u64 = 16 * 1024 * 1024;

/// The program, next to our own.
#[derive(Debug, Clone)]
pub struct Helper(PathBuf);

/// What it saw in a file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inside {
    /// What it is, in one word: pdf, picture, sheet. Its name can say anything.
    pub kind: Option<String>,
    pub text: Option<String>,
    pub small: Option<Vec<u8>>,
    pub large: Option<Vec<u8>>,
    /// Why it could not see everything.
    pub problem: Option<String>,
    /// With more memory it may see more.
    pub needs_more: bool,
}

/// How a film or a song can be played. It gets all of this back when somebody wants to see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Film {
    /// Some do not say how long they are.
    pub seconds: Option<f64>,
    pub has_picture: bool,
    pub has_sound: bool,
    /// The picture only has to be passed on. Everything else is a lot of work.
    pub is_copied: bool,
    /// So much memory it needs, about.
    pub megabytes: u32,
    #[serde(flatten)]
    how: Map<String, Value>,
}

impl Helper {
    /// Nothing if it is not installed. Everything else works without it.
    pub fn find() -> Option<Self> {
        let us = std::env::current_exe().ok()?;
        // Tests are one folder further down.
        let folders = us.ancestors().skip(1).take(2);
        folders.map(|folder| folder.join("raff-helper")).find(|path| path.is_file()).map(Self::at)
    }

    pub fn at(program: PathBuf) -> Self {
        Self(program)
    }

    fn command(&self, job: &str) -> Command {
        let mut helper = Command::new(&self.0);
        helper.arg(job).env_clear().kill_on_drop(true);
        if let Some(path) = std::env::var_os("PATH") {
            helper.env("PATH", path);
        }
        helper
    }

    /// It gets nothing but the open file, and where its own programs are.
    fn give(&self, job: &str, file: File, megabytes: u32, more: &[&str]) -> io::Result<Child> {
        let mut helper = self.command(job);
        helper.arg(megabytes.to_string()).args(more).stdin(file);
        helper.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
    }

    /// An error means that it could not even start.
    pub async fn look(&self, file: File, megabytes: u32) -> io::Result<Inside> {
        let (answer, ended) = listen(self.give("read", file, megabytes, &[])?).await?;
        let mut inside = understand(&answer);
        if ended.is_none_or(|status| status.signal() == Some(Signal::XCPU.as_raw())) {
            (inside.problem, inside.needs_more) = (Some("It takes too long.".into()), false);
        }
        Ok(inside)
    }

    /// Changes a picture, and says nothing but the new one. That only counts if it ends well.
    pub fn edit(&self, picture: File, megabytes: u32, how: &str) -> io::Result<Child> {
        self.give("edit", picture, megabytes, &[how])
    }

    /// Nothing if it cannot be played.
    pub async fn film(&self, file: File, megabytes: u32) -> io::Result<Option<Film>> {
        let (answer, _) = listen(self.give("film", file, megabytes, &[])?).await?;
        Ok(serde_json::from_slice(&answer).ok())
    }

    /// Plays it from this second on, in pieces that every browser takes one after the other.
    pub fn play(&self, file: File, megabytes: u32, from: f64, film: &Film) -> io::Result<Child> {
        let film = serde_json::to_string(film)?;
        self.give("play", file, megabytes, &[&from.to_string(), &film])
    }

    /// One that stays, and answers every line with one line.
    pub fn talk(&self, job: &'static str, folder: PathBuf, patience: Duration) -> Talk {
        Talk { helper: self.clone(), job, folder, patience, with: Mutex::default() }
    }
}

/// All that it says, and how it ended. Nothing if it took too long.
async fn listen(mut helper: Child) -> io::Result<(Vec<u8>, Option<ExitStatus>)> {
    let mut answer = Vec::new();
    let read = async {
        let Some(out) = &mut helper.stdout else { return Ok(0) };
        out.take(MOST).read_to_end(&mut answer).await
    };
    let is_in_time = matches!(timeout(PATIENCE, read).await, Ok(Ok(_)));
    helper.start_kill()?; // if it says too much
    let status = helper.wait().await?;
    Ok((answer, is_in_time.then_some(status)))
}

/// Every part is a letter, a length in four bytes, and so many bytes. The last one says whether
/// all went well, and if not, whether more memory may help. If it is missing, the helper died.
fn understand(mut answer: &[u8]) -> Inside {
    let mut inside = Inside {
        problem: Some("It is damaged, or needs too much memory.".into()),
        needs_more: true,
        ..Inside::default()
    };
    while let Some((&[part, a, b, c, d], rest)) = answer.split_first_chunk() {
        let length = u32::from_be_bytes([a, b, c, d]) as usize;
        let Some((bytes, rest)) = rest.split_at_checked(length) else { break };
        let text = || String::from_utf8_lossy(bytes).into_owned();
        match part {
            b'k' => inside.kind = Some(text()),
            b't' => inside.text = Some(text()),
            b's' => inside.small = Some(bytes.into()),
            b'l' => inside.large = Some(bytes.into()),
            b'.' => (inside.problem, inside.needs_more) = (None, false),
            b'!' | b'?' => {
                // Postgres does not take every letter, and files can hide strange ones.
                let why = text().chars().filter(|letter| !letter.is_control()).take(200).collect();
                (inside.problem, inside.needs_more) = (Some(why), part == b'?');
            }
            _ => {}
        }
        answer = rest;
    }
    inside
}

/// A conversation with a helper that stays. The first question starts it. If it dies, nobody hears
/// anything until they say that they know: a new one has forgotten what was only told to that one.
#[derive(Debug)]
pub struct Talk {
    helper: Helper,
    job: &'static str,
    folder: PathBuf,
    patience: Duration,
    with: Mutex<With>,
}

#[derive(Debug, Default)]
enum With {
    #[default]
    Nobody,
    Somebody(Box<Running>),
    Dead,
}

#[derive(Debug)]
struct Running {
    program: Child, // it is killed when this goes away
    to: ChildStdin,
    from: BufReader<ChildStdout>,
}

impl Talk {
    pub async fn ask<A: DeserializeOwned>(&self, question: &impl Serialize) -> io::Result<A> {
        let mut line = serde_json::to_vec(question)?;
        line.push(b'\n');
        let mut with = self.with.lock().await;
        // Whoever stops waiting in the middle takes the helper with them. Otherwise the next one
        // would get the answer to this question.
        let mut running = match std::mem::replace(&mut *with, With::Dead) {
            With::Somebody(running) => running,
            With::Nobody => self.start()?,
            With::Dead => return Err(io::Error::new(NotConnected, "the helper died")),
        };
        let answer = async {
            running.to.write_all(&line).await?;
            let mut answer = Vec::new();
            (&mut running.from).take(MOST).read_until(b'\n', &mut answer).await?;
            Ok::<_, io::Error>(serde_json::from_slice(&answer)?)
        };
        let answer = timeout(self.patience, answer).await??;
        *with = With::Somebody(running);
        Ok(answer)
    }

    /// If it died, the next question may start a new one.
    pub async fn go_on(&self) {
        let mut with = self.with.lock().await;
        if matches!(*with, With::Dead) {
            *with = With::Nobody;
        }
    }

    /// It finishes what it does, and goes. The next question starts a new one.
    pub async fn end(&self) {
        let with = std::mem::take(&mut *self.with.lock().await);
        if let With::Somebody(running) = with {
            let Running { mut program, to, .. } = *running;
            drop(to); // no more questions
            let _ = timeout(PATIENCE, program.wait()).await;
        }
    }

    fn start(&self) -> io::Result<Box<Running>> {
        let mut program = self.helper.command(self.job);
        let mut program =
            program.arg(&self.folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(to), Some(from)) = (program.stdin.take(), program.stdout.take()) else {
            return Err(io::Error::other("no way to talk to the helper"));
        };
        Ok(Box::new(Running { program, to, from: BufReader::new(from) }))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn what_was_said_before_it_died_counts() {
        let answer = [b"t\0\0\0\x05hello", &b"s\0\0\0\x02ab"[..], b".\0\0\0\0"].concat();
        let all = understand(&answer);
        assert_eq!(understand(b"k\0\0\0\x03zipk\0\0\0\x03doc").kind.as_deref(), Some("doc"));
        assert_eq!((all.text.as_deref(), all.small.as_deref()), (Some("hello"), Some(&b"ab"[..])));
        assert_eq!((all.large, all.problem), (None, None));

        let half = understand(&answer[..14]);
        assert_eq!((half.text.as_deref(), half.small), (Some("hello"), None));
        assert!(half.problem.is_some());
        assert!(half.needs_more, "it died, and more memory may help");
        // Postgres takes no text with a 0 in it, and the name of a part in a zip can have one.
        let why = understand(b"!\0\0\0\x05w\0h\ny");
        assert_eq!((why.problem.as_deref(), why.needs_more), (Some("why"), false));
        assert!(understand(b"?\0\0\0\x03why").needs_more);
        assert!(understand(b"").needs_more);
        assert!(understand(b"t\xff\xff\xff\xffhello").text.is_none());
    }

    /// Any program that says what it hears is enough to try it.
    fn echo(program: &str) -> Talk {
        Helper(Path::new(program).into()).talk("-", "-".into(), PATIENCE)
    }

    #[tokio::test]
    async fn a_dead_helper_is_replaced_when_everybody_knows() {
        let talk = echo("/usr/bin/cat"); // "cat - -"
        assert_eq!(talk.ask::<u32>(&7).await.unwrap(), 7);
        if let With::Somebody(running) = &mut *talk.with.lock().await {
            running.program.kill().await.unwrap();
        }
        talk.ask::<u32>(&8).await.unwrap_err();
        talk.ask::<u32>(&9).await.unwrap_err();
        talk.go_on().await;
        assert_eq!(talk.ask::<u32>(&10).await.unwrap(), 10);
        talk.go_on().await; // nothing was wrong
        assert_eq!(talk.ask::<u32>(&11).await.unwrap(), 11);
        echo("/not/there").ask::<u32>(&1).await.unwrap_err();
    }

    #[tokio::test]
    async fn who_stops_waiting_does_not_disturb_the_next() {
        let talk = echo("/usr/bin/cat");
        for number in 0..50 {
            let short = Duration::from_micros(number * 20);
            let _ = timeout(short, talk.ask::<u64>(&1_000_000)).await;
            talk.go_on().await;
            assert_eq!(talk.ask::<u64>(&number).await.unwrap(), number);
        }
    }
}
