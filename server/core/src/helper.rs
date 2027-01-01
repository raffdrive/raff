//! Talks to the helper, the program that looks inside files. It can die or hang at any moment, and
//! nothing it says is trusted: it is only shown.

use std::fs::File;
use std::io::{self, ErrorKind::NotConnected};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use tokio::time::timeout;

/// It gives up by itself after 20 seconds of work. A slow disk can make it longer.
pub const PATIENCE: Duration = Duration::from_mins(2);
/// More than the longest text and the largest picture together, and enough for a long document with
/// many pictures. It never says more at once.
const MOST: u64 = 64 * 1024 * 1024;

/// How the helper ends if somebody has to be asked for the password.
const LOCKED: i32 = 3;

/// The program, next to our own.
#[derive(Debug, Clone)]
pub struct Helper(PathBuf);

/// The folders of what it needs for more than the words of a text. It also works without.
#[derive(Debug, Clone, Default)]
pub struct Models {
    /// Without it, only the words themselves are found.
    pub meaning: Option<PathBuf>,
    /// Without it, nobody reads what is written in a picture.
    pub letters: Option<PathBuf>,
}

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
    /// What exactly went wrong with it, for the log.
    pub exactly: String,
    /// With more memory it may see more.
    pub needs_more: bool,
}

/// Why nothing could be made of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nothing {
    /// It needs a password, or another one.
    Locked,
    /// It is something else, or cannot be read.
    Cannot,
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
    /// So much memory it needs to change the picture, about.
    pub megabytes: u32,
    #[serde(flatten)]
    how: Map<String, Value>,
}

impl Film {
    /// So many megabytes it takes to play it.
    pub fn needs(&self) -> u32 {
        if self.is_copied { 100 } else { self.megabytes }
    }
}

impl Helper {
    /// Nothing if it is not installed. Everything else works without it.
    pub fn find() -> Option<Self> {
        let us = std::env::current_exe().ok()?;
        // Tests are one folder further down.
        let folders = us.ancestors().skip(1).take(2);
        folders.map(|folder| folder.join("raff-helper")).find(|path| path.is_file()).map(Self::at)
    }

    /// Where the models are that came with it.
    pub fn models(&self) -> Models {
        let folder = |name| {
            let folder = self.0.parent()?.parent()?.join("share/raff").join(name);
            folder.is_dir().then_some(folder)
        };
        Models { meaning: folder("meaning"), letters: folder("letters") }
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
    fn give(&self, job: &str, file: File, megabytes: u32, more: &[&str]) -> io::Result<Job> {
        let mut helper = self.command(job);
        helper.arg(megabytes.to_string()).args(more);
        begin(helper, file)
    }

    /// Makes something out of a document that a browser can show. Its password is in the
    /// environment: everybody on this computer can see the words after the name of a program.
    async fn make(
        &self,
        job: &str,
        file: File,
        megabytes: u32,
        more: &[&str],
        password: Option<&str>,
    ) -> io::Result<Result<Vec<u8>, Nothing>> {
        let mut helper = self.command(job);
        helper.arg(megabytes.to_string()).args(more);
        if let Some(password) = password {
            helper.env("PASSWORD", password);
        }
        let (answer, status) = listen(begin(helper, file)?).await?;
        Ok(match status.and_then(|status| status.code()) {
            Some(0) => Ok(answer),
            Some(LOCKED) => Err(Nothing::Locked),
            _ => Err(Nothing::Cannot),
        })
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

    /// The words that are written in a picture or a scan. Nothing if there are none. An error means
    /// that it could not begin, whatever the file is.
    pub async fn read_picture(
        &self,
        file: File,
        megabytes: u32,
        letters: &Path,
    ) -> io::Result<Inside> {
        let letters = letters.to_str().ok_or(io::ErrorKind::InvalidFilename)?;
        let job = self.give("scan", file, megabytes, &[letters])?;
        let (answer, ended) = listen_for(job, PATIENCE * 5).await?;
        if answer.is_empty() && ended.is_some_and(|status| status.code() == Some(1)) {
            return Err(io::Error::other("raff-helper cannot open its models"));
        }
        Ok(understand(&answer))
    }

    /// Changes a picture, and says nothing but the new one. That only counts if it ends well.
    pub fn edit(&self, picture: File, megabytes: u32, how: &str) -> io::Result<Job> {
        self.give("edit", picture, megabytes, &[how])
    }

    /// What a photo knows about itself, as JSON. Nothing if it is not one.
    pub async fn about(&self, picture: File, megabytes: u32) -> io::Result<Option<Vec<u8>>> {
        let (answer, _) = listen(self.give("about", picture, megabytes, &[])?).await?;
        Ok(Some(answer).filter(|answer| !answer.is_empty()))
    }

    /// Nothing if it cannot be played.
    pub async fn film(&self, file: File, megabytes: u32) -> io::Result<Option<Film>> {
        let (answer, _) = listen(self.give("film", file, megabytes, &[])?).await?;
        Ok(serde_json::from_slice(&answer).ok())
    }

    /// Plays it from this second on, in pieces that every browser takes one after the other.
    pub fn play(&self, file: File, megabytes: u32, from: f64, film: &Film) -> io::Result<Job> {
        let film = serde_json::to_string(film)?;
        self.give("play", file, megabytes, &[&from.to_string(), &film])
    }

    /// 50 moments of a film, as one WebP. Nothing if there is nothing to see.
    pub async fn scenes(
        &self,
        file: File,
        megabytes: u32,
        film: &Film,
    ) -> io::Result<Option<Vec<u8>>> {
        let film = serde_json::to_string(film)?;
        let (webp, _) = listen(self.give("scenes", file, megabytes, &[&film])?).await?;
        Ok(Some(webp).filter(|webp| !webp.is_empty()))
    }

    /// One sheet of a table, or so many lines of it, as JSON in gzip.
    pub async fn table(
        &self,
        file: File,
        megabytes: u32,
        (sheet, most): (u32, u32),
        password: Option<&str>,
    ) -> io::Result<Result<Vec<u8>, Nothing>> {
        let more = [&*sheet.to_string(), &*most.to_string()];
        self.make("table", file, megabytes, &more, password).await
    }

    /// A document of Word, PowerPoint or LibreOffice as a PDF.
    pub async fn pdf(
        &self,
        file: File,
        megabytes: u32,
        password: Option<&str>,
    ) -> io::Result<Result<Vec<u8>, Nothing>> {
        self.make("pdf", file, megabytes, &[], password).await
    }

    /// A small picture of its first page.
    pub async fn cover(&self, file: File, megabytes: u32) -> io::Result<Option<Vec<u8>>> {
        let (answer, _) = listen(self.give("cover", file, megabytes, &[])?).await?;
        Ok(understand(&answer).small)
    }

    /// Looks into a zip or takes something out of it: see the helper for the words.
    pub fn zip(&self, file: File, megabytes: u32, words: &[&str]) -> io::Result<Job> {
        self.give("zip", file, megabytes, words)
    }

    /// One that stays, and answers every line with one line. It gets nothing but these folders.
    pub fn talk(&self, job: &'static str, folders: Vec<PathBuf>, patience: Duration) -> Talk {
        Talk { helper: self.clone(), job, folders, patience, with: Mutex::default() }
    }
}

/// A helper that works on one file. When this goes away, it ends, and so does every program that it
/// started itself: they are one group.
#[derive(Debug)]
pub struct Job(Child);

impl Job {
    /// What it says. Only once.
    pub fn out(&mut self) -> Option<ChildStdout> {
        self.0.stdout.take()
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.0.wait().await
    }

    fn stop(&self) {
        // Without an ID, it ended already.
        let id = self.0.id().and_then(|id| Pid::from_raw(id.cast_signed()));
        let _ = id.map(|id| kill_process_group(id, Signal::KILL));
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}

fn begin(mut helper: Command, file: File) -> io::Result<Job> {
    helper.stdin(file).process_group(0);
    helper.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map(Job)
}

/// All that it says, and how it ended. Nothing if it took too long or said too much.
async fn listen(helper: Job) -> io::Result<(Vec<u8>, Option<ExitStatus>)> {
    listen_for(helper, PATIENCE).await
}

async fn listen_for(
    mut helper: Job,
    patience: Duration,
) -> io::Result<(Vec<u8>, Option<ExitStatus>)> {
    let (mut out, mut answer) = (helper.out(), Vec::new());
    let read = async {
        let Some(out) = &mut out else { return Ok(0) };
        out.take(MOST + 1).read_to_end(&mut answer).await
    };
    let is_all = matches!(timeout(patience, read).await, Ok(Ok(bytes)) if bytes as u64 <= MOST);
    helper.stop(); // if it says too much
    let status = helper.wait().await?;
    Ok((answer, is_all.then_some(status)))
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
                let all = text();
                let (why, exactly) = all.split_once('\n').unwrap_or((&all, ""));
                let clean =
                    |text: &str| text.chars().filter(|one| !one.is_control()).take(200).collect();
                let why = clean(why);
                inside.exactly = clean(exactly);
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
    folders: Vec<PathBuf>,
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
        // Until it is gone, nobody starts another one: only one can have the folder.
        let mut with = self.with.lock().await;
        if let With::Somebody(running) = std::mem::take(&mut *with) {
            let Running { mut program, to, .. } = *running;
            drop(to); // no more questions
            let _ = timeout(PATIENCE, program.wait()).await;
        }
    }

    fn start(&self) -> io::Result<Box<Running>> {
        let mut program = self.helper.command(self.job);
        let mut program =
            program.args(&self.folders).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(to), Some(from)) = (program.stdin.take(), program.stdout.take()) else {
            return Err(io::Error::other("no way to talk to the helper"));
        };
        Ok(Box::new(Running { program, to, from: BufReader::new(from) }))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use tokio::time::sleep;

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
        let why = understand(b"!\0\0\0\x07w\0hy\nPN");
        assert_eq!((why.problem.as_deref(), why.needs_more), (Some("why"), false));
        assert_eq!(why.exactly, "PN");
        assert!(understand(b"?\0\0\0\x03why").needs_more);
        assert!(understand(b"").needs_more);
        assert!(understand(b"t\xff\xff\xff\xffhello").text.is_none());
    }

    /// Any program that says what it hears is enough to try it.
    fn echo(program: &str) -> Talk {
        Helper(Path::new(program).into()).talk("-", vec!["-".into()], PATIENCE)
    }

    /// So many seconds of sleep nobody else asks for.
    fn is_asleep() -> bool {
        let all = std::fs::read_dir("/proc").unwrap().flatten();
        let words = |it: std::fs::DirEntry| std::fs::read(it.path().join("cmdline")).ok();
        all.filter_map(words).any(|words| words == b"sleep\x0086399\0")
    }

    /// The helper starts other programs. They must not go on when nobody wants the answer any more.
    #[tokio::test]
    async fn nothing_goes_on_without_us() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("helper");
        std::fs::write(&program, "#!/bin/sh\nsleep 86399 | cat").unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o700)).unwrap();
        let helper = Helper::at(program);
        let film = helper.film(File::open("/dev/null").unwrap(), 100);
        timeout(Duration::from_millis(500), async {
            tokio::join!(film, async {
                while !is_asleep() {
                    sleep(Duration::from_millis(5)).await;
                }
                std::future::pending::<()>().await;
            })
        })
        .await
        .unwrap_err();
        for _ in 0..200 {
            if !is_asleep() {
                return;
            }
            sleep(Duration::from_millis(5)).await;
        }
        panic!("it still runs");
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
