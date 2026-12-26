//! Asks a virus scanner, over the network. This is how ClamAV wants to be asked.

use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Clean,
    Infected,
    /// Too big, or locked with a password.
    NotScannable,
}

/// Where it is, such as `clamav:3310`.
#[derive(Debug, Clone)]
pub struct Scanner(pub String);

/// It has to answer within this time. Big archives are slow.
const PATIENCE: Duration = Duration::from_mins(10);
const PIECE: usize = 64 * 1024;

impl Scanner {
    pub async fn is_there(&self) -> bool {
        let ask = async {
            let mut stream = TcpStream::connect(&self.0).await?;
            stream.write_all(b"zPING\0").await?;
            read_answer(&mut stream).await
        };
        matches!(timeout(Duration::from_secs(10), ask).await, Ok(Ok(answer)) if answer == "PONG")
    }

    /// Anything that is not a clear answer is an error, and never counts as clean.
    pub async fn scan(&self, file: impl AsyncRead) -> io::Result<Verdict> {
        timeout(PATIENCE, self.ask(file)).await?
    }

    async fn ask(&self, file: impl AsyncRead) -> io::Result<Verdict> {
        let mut file = std::pin::pin!(file);
        let mut stream = TcpStream::connect(&self.0).await?;
        stream.write_all(b"zINSTREAM\0").await?;
        // Every piece comes after its length. A piece without anything is the end.
        let mut piece = Vec::with_capacity(PIECE);
        loop {
            piece.clear();
            let bytes = file.read_buf(&mut piece).await?;
            let length = u32::try_from(bytes).map_err(io::Error::other)?;
            let sent = async {
                stream.write_u32(length).await?;
                stream.write_all(&piece).await
            };
            // If the file is too big for the scanner, it hangs up. Its answer says so.
            if sent.await.is_err() || bytes == 0 {
                break;
            }
        }
        let answer = read_answer(&mut stream).await?;
        verdict(&answer).ok_or_else(|| io::Error::other(format!("the scanner said: {answer}")))
    }
}

async fn read_answer(stream: &mut TcpStream) -> io::Result<String> {
    let mut answer = String::new();
    stream.take(1000).read_to_string(&mut answer).await?;
    Ok(answer.trim_end_matches('\0').trim().to_owned())
}

fn verdict(answer: &str) -> Option<Verdict> {
    if answer == "stream: OK" {
        return Some(Verdict::Clean);
    }
    if answer.starts_with("INSTREAM size limit exceeded") {
        return Some(Verdict::NotScannable);
    }
    let virus = answer.strip_prefix("stream: ")?.strip_suffix(" FOUND")?;
    let is_guess = ["Heuristics.Encrypted.", "Heuristics.Limits.Exceeded"];
    let is_guess = is_guess.iter().any(|name| virus.starts_with(name));
    Some(if is_guess { Verdict::NotScannable } else { Verdict::Infected })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_answer_counts() {
        for (answer, expected) in [
            ("stream: OK", Some(Verdict::Clean)),
            ("stream: Eicar-Signature FOUND", Some(Verdict::Infected)),
            ("stream: Heuristics.Encrypted.Zip FOUND", Some(Verdict::NotScannable)),
            ("stream: Heuristics.Limits.Exceeded.MaxFileSize FOUND", Some(Verdict::NotScannable)),
            ("INSTREAM size limit exceeded. ERROR", Some(Verdict::NotScannable)),
            ("stream: Can't allocate memory ERROR", None),
            ("", None),
            ("OK", None),
        ] {
            assert_eq!(verdict(answer), expected, "{answer}");
        }
    }
}
