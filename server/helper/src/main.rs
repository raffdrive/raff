//! The helper looks inside files. Such a file can come from anybody and be broken or evil, so this
//! is a program of its own: it may die at any moment, and the server only starts the next one.
//!
//! - `raff-helper read <megabytes> < file` says what is inside one file, and ends. It takes no more
//!   memory than that.
//! - `raff-helper edit <megabytes> <changes> < picture` writes the changed picture.
//! - `raff-helper film <megabytes> < film` says how a browser can play it.
//! - `raff-helper play <megabytes> <second> <what film said> < film` writes it like that, from this
//!   second on.
//! - `raff-helper index <folder>` keeps the words of all files in this folder.
//! - `raff-helper find <folder>` looks for words in it.

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::os::fd::AsFd;

mod documents;
mod edit;
mod film;
mod find;
mod index;
mod limits;
mod pictures;
mod read;
mod words;
mod xml;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

/// Of work, not of waiting. No good file needs longer.
const SECONDS: u64 = 20;

fn input() -> io::Result<File> {
    Ok(File::from(io::stdin().as_fd().try_clone_to_owned()?))
}

fn main() -> Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["read", megabytes] => {
            limits::not_in_a_hurry()?;
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            read::read(&input()?, io::stdout().lock())
        }
        // Somebody waits for these.
        ["edit", megabytes, how] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            edit::edit(&input()?, how, BufWriter::new(io::stdout().lock()))
        }
        ["film", megabytes] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            film::look(&input()?, io::stdout().lock())
        }
        // It works as long as somebody watches.
        ["play", megabytes, from, film] => {
            limits::only_what_is_open(megabytes.parse()?, None)?;
            film::play(&input()?, from.parse()?, &serde_json::from_str(film)?)
        }
        ["index", folder] => {
            limits::not_in_a_hurry()?;
            fs::create_dir_all(folder)?; // somebody deleted it
            limits::only_this_folder(folder.as_ref(), 200)?;
            index::run(folder.as_ref(), io::stdin().lock(), io::stdout().lock())
        }
        ["find", folder] => {
            fs::create_dir_all(folder)?;
            limits::only_this_folder(folder.as_ref(), 200)?;
            find::run(folder.as_ref(), io::stdin().lock(), io::stdout().lock())
        }
        _ => Err("use: raff-helper read <megabytes> < file".into()),
    }
}
