//! The helper looks inside files. Such a file can come from anybody and be broken or evil, so this
//! is a program of its own: it may die at any moment, and the server only starts the next one.
//!
//! - `raff-helper read <megabytes> < file` says what is inside one file, and ends. It takes no more
//!   memory than that.
//! - `raff-helper scan <megabytes> <models> < file` says what is written in a picture, or in a PDF
//!   that is nothing but pictures.
//! - `raff-helper edit <megabytes> <changes> < picture` writes the changed picture.
//! - `raff-helper about <megabytes> < picture` says when, where and with what it was taken.
//! - `raff-helper film <megabytes> < film` says how a browser can play it.
//! - `raff-helper play <megabytes> <second> <what film said> < film` writes it like that, from this
//!   second on.
//! - `raff-helper scenes <megabytes> <what film said> < film` puts 50 moments of it on one picture.
//! - `raff-helper table <megabytes> <sheet> <lines> < file` writes one sheet of a table, or its first
//!   lines, as JSON in gzip.
//! - `raff-helper pdf <megabytes> < file` writes a document of Office as a PDF, and `cover` only a
//!   small picture of its first page.
//! - For `table` and `pdf`, `PASSWORD` in the environment opens a file that is locked. If it is missing
//!   or wrong, the helper ends with 3.
//! - `raff-helper zip <megabytes> list <folder> < zip` says what is in this folder of a zip. `file`
//!   with its number writes one file of it, `some` with a list writes a new zip, and `all` writes
//!   everything, one after the other.
//! - `raff-helper index <folder>` keeps the words of all files in this folder.
//! - `raff-helper find <folder>` looks for words in it.
//! - `raff-helper mean <model> <folder>` keeps what they are about, and finds them by that.

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::os::fd::AsFd;
use std::process::ExitCode;

mod about;
mod documents;
mod edit;
mod film;
mod find;
mod index;
mod letters;
mod limits;
mod lines;
mod mean;
mod meaning;
mod model;
mod office;
mod pictures;
mod pieces;
mod read;
mod scan;
mod scenes;
mod splitter;
mod table;
mod unlock;
mod words;
mod xml;
mod zips;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

/// Of work, not of waiting. No good file needs longer.
const SECONDS: u64 = 20;
/// For reading a book from its pictures.
const LONG: u64 = 300;

fn input() -> io::Result<File> {
    Ok(File::from(io::stdin().as_fd().try_clone_to_owned()?))
}

/// How it ends if somebody has to be asked for the password.
const LOCKED: u8 = 3;

fn main() -> ExitCode {
    let Err(error) = work() else { return ExitCode::SUCCESS };
    eprintln!("Error: {error:?}");
    if error.is::<unlock::Locked>() { ExitCode::from(LOCKED) } else { ExitCode::FAILURE }
}

fn work() -> Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["read", megabytes] => {
            limits::not_in_a_hurry()?;
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            read::read(&input()?, io::stdout().lock())
        }
        ["scan", megabytes, models] => {
            limits::not_in_a_hurry()?;
            // The models are ours, and open before the file is.
            let eyes = scan::Eyes::open(models.as_ref())?;
            limits::only_what_is_open(megabytes.parse()?, Some(LONG))?;
            eyes.scan(&input()?, io::stdout().lock())
        }
        // Somebody waits for these.
        ["edit", megabytes, how] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            edit::edit(&input()?, how, BufWriter::new(io::stdout().lock()))
        }
        ["about", megabytes] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            about::about(&input()?, io::stdout().lock())
        }
        ["film", megabytes] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            film::look(&input()?, io::stdout().lock())
        }
        ["scenes", megabytes, film] => {
            limits::not_in_a_hurry()?;
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            scenes::scenes(&input()?, &serde_json::from_str(film)?, io::stdout().lock())
        }
        ["table", megabytes, sheet, most] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            table::table(
                &mut unlock::open(input()?)?,
                sheet.parse()?,
                most.parse()?,
                io::stdout().lock(),
            )
        }
        ["pdf", megabytes] => {
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS))?;
            office::pdf(&mut unlock::open(input()?)?, io::stdout().lock())
        }
        ["cover", megabytes] => {
            limits::not_in_a_hurry()?;
            limits::only_what_is_open(megabytes.parse()?, Some(SECONDS / 2))?;
            office::cover(&mut input()?, io::stdout().lock())
        }
        // It works as long as somebody watches.
        ["play", megabytes, from, film] => {
            limits::only_what_is_open(megabytes.parse()?, None)?;
            film::play(&input()?, from.parse()?, &serde_json::from_str(film)?)
        }
        ["zip", megabytes, what, ref more @ ..] => {
            // To look at the list is quick. The bytes take as long as somebody takes them.
            let seconds = (what == "list").then_some(SECONDS);
            limits::only_what_is_open(megabytes.parse()?, seconds)?;
            let (zip, out) = (input()?, BufWriter::new(io::stdout().lock()));
            match (what, more) {
                ("list", [folder]) => zips::list(zip, folder, out),
                ("file", [at]) => zips::file(zip, at.parse()?, out),
                ("some", wanted) => zips::some(zip, wanted, out),
                ("all", []) => zips::all(zip, out),
                _ => Err("list, file, some or all".into()),
            }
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
        ["mean", model, folder] => {
            fs::create_dir_all(folder)?;
            let (model, folder) = (model.as_ref(), folder.as_ref());
            limits::only_these_folders(&[model], folder, 300)?;
            mean::run(model, folder, io::stdin().lock(), io::stdout().lock())
        }
        _ => Err("use: raff-helper read <megabytes> < file".into()),
    }
}
