//! What is in a zip, without unpacking all of it: only its list is read, and that is at the end. A
//! zip can say anything about itself, so nothing here is more than words and bytes on their way out.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, BufReader, Read, Write};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::Encoding;
use serde::Serialize;
use time::{OffsetDateTime, PrimitiveDateTime, serde::rfc3339};
use zip::read::{ZipFile, ZipFileEntry};
use zip::{ExtraField, ZipArchive, ZipWriter};

use crate::Result;

/// Nobody looks through more lines than this.
const MOST_LINES: usize = 10_000;
const PIECE: usize = 64 * 1024;
/// Instead of the length of the next piece: the rest of this file cannot be read.
const BROKEN: u32 = u32::MAX;

/// A file or folder in a zip.
struct Entry {
    at: usize,
    /// Its folders and its name.
    path: Vec<String>,
    is_folder: bool,
    is_locked: bool,
    is_link: bool,
    bytes: u64,
    changed_at: Option<OffsetDateTime>,
}

struct Zip {
    zip: ZipArchive<BufReader<File>>,
    entries: Vec<Entry>,
}

/// A line of a folder in a zip.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    /// The number of a file, or the whole path of a folder with a "/" at its end.
    id: String,
    name: String,
    is_folder: bool,
    is_locked: bool,
    bytes: u64,
    #[serde(with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    items: Vec<Line>,
    /// There are too many to show them all.
    is_whole: bool,
}

/// Comes before the bytes of a file, in a line of its own.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    name: String,
    bytes: u64,
    is_locked: bool,
}

/// Comes before everything that is unpacked.
#[derive(Serialize)]
struct Whole {
    /// If all of it is in one folder, there is no need for another one around it.
    folder: Option<String>,
    bytes: u64,
}

/// Comes before each file and folder that is unpacked.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Unpacked<'a> {
    path: &'a [String],
    is_folder: bool,
    is_locked: bool,
    is_link: bool,
    bytes: u64,
    #[serde(with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
}

/// What is in this folder of the zip. Nothing if there is no such folder.
pub fn list(file: File, folder: &str, mut out: impl Write) -> Result<()> {
    let zip = Zip::open(file)?;
    let folder = clean(folder);
    let mut lines = BTreeMap::new();
    let mut is_there = folder.is_empty();
    for entry in &zip.entries {
        let Some((name, below)) = entry.path.strip_prefix(&*folder).and_then(<[_]>::split_first)
        else {
            is_there |= entry.is_folder && entry.path == folder;
            continue;
        };
        let is_folder = entry.is_folder || !below.is_empty();
        // A folder is one line, however much is in it.
        let key = (!is_folder, name.to_lowercase(), name, if is_folder { 0 } else { entry.at });
        let line = lines.entry(key).or_insert_with(|| Line {
            id: match is_folder {
                true => [&*folder, &[name.clone(), String::new()]].concat().join("/"),
                false => entry.at.to_string(),
            },
            name: name.clone(),
            is_folder,
            is_locked: !is_folder && entry.is_locked,
            bytes: 0,
            changed_at: None,
        });
        line.bytes = line.bytes.saturating_add(entry.bytes);
        line.changed_at = line.changed_at.max(entry.changed_at);
    }
    if lines.is_empty() && !is_there {
        return Err("no such folder".into());
    }
    let is_whole = lines.len() <= MOST_LINES;
    let items = lines.into_values().take(MOST_LINES).collect();
    Ok(serde_json::to_writer(&mut out, &Listing { items, is_whole })?)
}

/// The bytes of one file in it.
pub fn file(file: File, at: usize, mut out: impl Write) -> Result<()> {
    let mut zip = Zip::open(file)?;
    let entry = zip.entries.iter().find(|entry| entry.at == at && !entry.is_folder);
    let entry = entry.ok_or("no such file")?;
    let (bytes, is_locked) = (entry.bytes, entry.is_locked);
    let name = entry.path.last().cloned().unwrap_or_default();
    line(&mut out, &Start { name, bytes, is_locked })?;
    if !is_locked {
        whole(&mut zip.zip.by_index(at)?, bytes, &mut out)?;
    }
    Ok(out.flush()?)
}

/// It says at its end whether all of it was right. So the last piece waits for that, and nobody takes
/// a damaged file for a good one.
fn whole(file: &mut impl Read, bytes: u64, out: &mut impl Write) -> Result<()> {
    let (mut piece, mut last, mut left) = (vec![0; PIECE], Vec::new(), bytes);
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            break;
        }
        left = left.checked_sub(read as u64).ok_or("longer than it says")?;
        out.write_all(&last)?;
        last.clear();
        last.extend_from_slice(piece.get(..read).unwrap_or_default());
    }
    if left > 0 {
        return Err("shorter than it says".into());
    }
    Ok(out.write_all(&last)?)
}

/// Some of it as a new zip: files by their number, and folders with everything in them. What is
/// packed already stays as it is.
pub fn some(file: File, wanted: &[&str], mut out: impl Write) -> Result<()> {
    let mut zip = Zip::open(file)?;
    let folders: Vec<_> = wanted
        .iter()
        .filter(|id| id.ends_with('/'))
        .map(|id| clean(id))
        .filter(|it| !it.is_empty())
        .collect();
    let files: Vec<usize> = wanted.iter().filter_map(|id| id.parse().ok()).collect();
    let name = match (&*folders, &*files) {
        ([one], []) => one.last().cloned(),
        _ => None,
    };
    let name = name.unwrap_or_else(|| "Files".into()) + ".zip";
    line(&mut out, &Start { name, bytes: 0, is_locked: false })?;
    let mut new = ZipWriter::new_stream(out);
    let mut names = HashMap::new();
    for entry in &zip.entries {
        // The folders above what somebody wants are not a part of it.
        let folder = folders.iter().find(|folder| entry.path.starts_with(folder));
        let path = match folder {
            Some(folder) => entry.path.get(folder.len() - 1..),
            None if files.contains(&entry.at) => entry.path.last().map(std::slice::from_ref),
            None => None,
        };
        let Some(path) = path.map(|path| path.join("/")) else { continue };
        let path = if entry.is_folder { path + "/" } else { path };
        // Some zips have the same name twice, and ours never do.
        let same: &mut u32 = names.entry(path.clone()).or_default();
        *same += 1;
        let path = match *same {
            1 => path,
            _ if entry.is_folder => continue,
            number => numbered(&path, number),
        };
        new.raw_copy_file_rename(zip.zip.by_index_raw(entry.at)?, path)?;
    }
    new.finish()?;
    Ok(())
}

fn numbered(path: &str, number: u32) -> String {
    match path.rsplit_once('.') {
        Some((first, ending)) if !ending.contains('/') => format!("{first} ({number}).{ending}"),
        _ => format!("{path} ({number})"),
    }
}

/// All of it, one after the other. One broken file says nothing about the others.
pub fn all(file: File, mut out: impl Write) -> Result<()> {
    let Zip { mut zip, mut entries } = Zip::open(file)?;
    let bytes = entries.iter().fold(0, |all: u64, entry| all.saturating_add(entry.bytes));
    let first = entries.first().and_then(|entry| entry.path.first()).cloned();
    let is_around = |entry: &Entry| {
        entry.path.first() == first.as_ref() && (entry.is_folder || entry.path.len() > 1)
    };
    let folder = first.clone().filter(|_| entries.iter().all(is_around));
    if folder.is_some() {
        entries.iter_mut().for_each(|entry| drop(entry.path.remove(0)));
        entries.retain(|entry| !entry.path.is_empty());
    }
    line(&mut out, &Whole { folder, bytes })?;
    for entry in entries {
        let Entry { at, path, is_folder, is_locked, is_link, bytes, changed_at } = entry;
        let is_needed = !is_folder && !is_locked && !is_link;
        let mut file = if is_needed { zip.by_index(at).ok() } else { None };
        let changed_at = file.as_ref().and_then(exact).or(changed_at);
        let path = &*path;
        line(&mut out, &Unpacked { path, is_folder, is_locked, is_link, bytes, changed_at })?;
        if is_needed {
            let is_good = file.as_mut().map(|file| pieces(file, bytes, &mut out)).transpose()?;
            let end = if is_good == Some(true) { 0 } else { BROKEN };
            out.write_all(&end.to_be_bytes())?;
        }
    }
    Ok(out.flush()?)
}

/// Every piece with its length before it. An error is only what is wrong with the way out.
fn pieces(file: &mut impl Read, bytes: u64, out: &mut impl Write) -> io::Result<bool> {
    let (mut piece, mut left) = (vec![0; PIECE], bytes);
    loop {
        // It checks at the end whether everything was right.
        let Ok(read) = file.read(&mut piece) else { return Ok(false) };
        if read == 0 {
            return Ok(left == 0);
        }
        // More than it said can be a trick to fill the disk.
        let Some(less) = left.checked_sub(read as u64) else { return Ok(false) };
        left = less;
        out.write_all(&u32::try_from(read).unwrap_or(BROKEN).to_be_bytes())?;
        out.write_all(piece.get(..read).unwrap_or_default())?;
    }
}

fn line(out: &mut impl Write, what: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *out, what)?;
    Ok(out.write_all(b"\n")?)
}

/// The folders and the name in a path. What leads somewhere else is left out.
fn clean(path: &str) -> Vec<String> {
    let parts = path.split('/').filter(|part| !matches!(*part, "" | "." | ".."));
    parts.map(|part| part.replace('\0', "")).collect()
}

impl Zip {
    fn open(file: File) -> Result<Self> {
        let zip = ZipArchive::new(BufReader::new(file))?;
        let all = || (0..zip.len()).filter_map(|at| Some((at, zip.by_index_data(at).ok()?)));
        let names = Names::of(all().map(|(_, entry)| entry));
        let entries = all().map(|(at, entry)| Entry {
            at,
            path: clean(&names.read(&entry)),
            is_folder: entry.is_dir(),
            is_locked: entry.encrypted(),
            is_link: entry.is_symlink(),
            bytes: if entry.is_dir() { 0 } else { entry.size() },
            // What the clock on the wall said.
            changed_at: entry
                .last_modified()
                .and_then(|at| Some(PrimitiveDateTime::try_from(at).ok()?.assume_utc())),
        });
        // What a Mac writes about the files is nothing that anybody put there.
        let is_real = |entry: &Entry| {
            entry.path.first().is_some_and(|first| first != "__MACOSX")
                && entry.path.last().is_some_and(|name| name != ".DS_Store")
        };
        let entries = entries.filter(is_real).collect();
        Ok(Self { zip, entries })
    }
}

/// Old programs do not say in which alphabet the names are, and some take the "\" of Windows for the
/// end of a folder. All names together tell more than each of them.
struct Names {
    alphabet: &'static Encoding,
    is_windows: bool,
}

impl Names {
    fn of<'a>(entries: impl Iterator<Item = ZipFileEntry<'a>>) -> Self {
        let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
        let (mut has_slash, mut has_back) = (false, false);
        for entry in entries {
            let name = entry.name_raw();
            has_slash |= name.contains(&b'/');
            has_back |= name.contains(&b'\\');
            if str::from_utf8(name).is_err() {
                detector.feed(name, false);
                detector.feed(b"\n", false);
            }
        }
        detector.feed(b"", true);
        let alphabet = detector.guess(None, Utf8Detection::Deny);
        Self { alphabet, is_windows: has_back && !has_slash }
    }

    fn read(&self, entry: &ZipFileEntry<'_>) -> String {
        let raw = entry.name_raw();
        let name = match str::from_utf8(raw) {
            Ok(name) => name.to_owned(),
            Err(_) => self.alphabet.decode_without_bom_handling(raw).0.into_owned(),
        };
        if self.is_windows { name.replace('\\', "/") } else { name }
    }
}

/// Some programs write down the exact second, whatever the clock on the wall said.
fn exact(file: &ZipFile<'_, BufReader<File>>) -> Option<OffsetDateTime> {
    let seconds = file.extra_data_fields().find_map(|field| match field {
        ExtraField::ExtendedTimestamp(times) => times.mod_time(),
        _ => None,
    });
    OffsetDateTime::from_unix_timestamp(seconds?.into()).ok()
}
