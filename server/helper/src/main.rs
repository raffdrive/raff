//! The helper looks inside files. Such a file can come from anybody and be broken or evil, so this
//! is a program of its own: it may die at any moment, and the server only starts the next one.
//!
//! `raff-helper read <megabytes> < file` says what is inside one file, and ends. It takes no more
//! memory than that.

use std::error::Error;
use std::fs::File;
use std::io;
use std::os::fd::AsFd;

mod documents;
mod limits;
mod pictures;
mod read;
mod xml;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

fn main() -> Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["read", megabytes] => {
            limits::only_what_is_open(megabytes.parse()?)?;
            let file = File::from(io::stdin().as_fd().try_clone_to_owned()?);
            read::read(&file, io::stdout().lock())
        }
        _ => Err("use: raff-helper read <megabytes> < file".into()),
    }
}
