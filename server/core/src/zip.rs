//! A zip that is sent while it is written. At its end is a list of everything in it. The libraries
//! keep that list in memory, and a few people with huge folders could bring a small server down.
//! Here it waits on the disk, so a zip with a million files needs as little memory as a small one.
//!
//! The format: <https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT>

use std::io::{self, Cursor};
use std::mem;

use crc32fast::Hasher;
use time::OffsetDateTime;
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufWriter};

/// The version of the format, and the first one that knows long numbers.
const NORMAL: u16 = 20;
const LONG: u16 = 45;
/// What somebody may do with a file is written down as on Linux.
const LIKE_LINUX: u16 = 3 << 8;
/// The name is written in UTF-8.
const UTF8: u16 = 1 << 11;
/// The checksum comes after the file, because nobody knows it before.
const CHECKSUM_LATER: u16 = 1 << 3;

pub struct Zip {
    /// What comes at the end.
    list: BufWriter<File>,
    entries: u64,
    /// What nobody has taken yet.
    waiting: Vec<u8>,
    /// How long the zip is, together with what is waiting.
    bytes: u64,
}

/// A file or folder in the zip.
pub struct Entry {
    path: String,
    changed_at: OffsetDateTime,
    bytes: u64,
    /// Where it starts.
    position: u64,
    written: u64,
    checksum: Hasher,
}

impl Zip {
    /// Needs an empty file for the list.
    pub fn new(list: File) -> Self {
        Self { list: BufWriter::new(list), entries: 0, waiting: Vec::new(), bytes: 0 }
    }

    /// Begins a file with so many bytes, or a folder if the path ends with a "/".
    pub fn begin(
        &mut self,
        path: String,
        changed_at: OffsetDateTime,
        bytes: u64,
    ) -> io::Result<Entry> {
        let (position, checksum) = (self.bytes, Hasher::new());
        let entry = Entry { path, changed_at, bytes, position, written: 0, checksum };
        let (size, long) = if entry.is_long() { (u32::MAX, long(&[0, 0])) } else { (0, vec![]) };
        let more = [long, entry.exact_time()].concat();
        self.put(&[b"PK\x03\x04", &*entry.head(0, size, &more)?, entry.path.as_bytes(), &more]);
        Ok(entry)
    }

    pub fn write(&mut self, entry: &mut Entry, bytes: &[u8]) {
        entry.checksum.update(bytes);
        entry.written += bytes.len() as u64;
        self.put(&[bytes]);
    }

    /// An error if it did not get as many bytes as it should.
    pub async fn end(&mut self, entry: Entry) -> io::Result<()> {
        if entry.written != entry.bytes {
            return Err(io::Error::other(format!("{} has another length", entry.path)));
        }
        let checksum = entry.checksum.clone().finalize();
        let (bytes, size) = (entry.bytes.to_le_bytes(), short(entry.bytes));
        if entry.bytes > 0 {
            let size = if entry.is_long() { &bytes[..] } else { &size.to_le_bytes() };
            self.put(&[b"PK\x07\x08", &checksum.to_le_bytes(), size, size]);
        }

        let mut numbers = Vec::new();
        if entry.is_long() {
            numbers.extend([entry.bytes, entry.bytes]);
        }
        if short(entry.position) == u32::MAX {
            numbers.push(entry.position);
        }
        let long = if numbers.is_empty() { vec![] } else { long(&numbers) };
        let more = [long, entry.exact_time()].concat();
        let rights =
            if entry.path.ends_with('/') { 0o040_755 << 16 | 0x10 } else { 0o100_644_u32 << 16 };
        let line = [
            &b"PK\x01\x02"[..],
            &(LIKE_LINUX | NORMAL).to_le_bytes(),
            &entry.head(checksum, size, &more)?,
            &[0; 6], // no comment, on the first disk, nothing special
            &rights.to_le_bytes(),
            &short(entry.position).to_le_bytes(),
            entry.path.as_bytes(),
            &more,
        ];
        self.list.write_all(&line.concat()).await?;
        self.entries += 1;
        Ok(())
    }

    /// Takes what is waiting if it is at least so much.
    pub fn take(&mut self, from: usize) -> Option<Vec<u8>> {
        (self.waiting.len() >= from).then(|| mem::take(&mut self.waiting))
    }

    /// The rest of the zip.
    pub async fn finish(mut self) -> io::Result<impl AsyncRead + use<>> {
        self.list.flush().await?;
        let mut list = self.list.into_inner();
        let (start, bytes) = (self.bytes, list.stream_position().await?);
        list.rewind().await?;

        let (entries, some) = (self.entries, u16::try_from(self.entries).unwrap_or(u16::MAX));
        let mut end = Vec::new();
        if some == u16::MAX || short(start) == u32::MAX || short(bytes) == u32::MAX {
            let numbers = [entries, entries, bytes, start].map(u64::to_le_bytes);
            end.extend(b"PK\x06\x06\x2c\0\0\0\0\0\0\0"); // 44 more bytes
            end.extend([LIKE_LINUX | LONG, LONG].map(u16::to_le_bytes).concat());
            end.extend([0; 8]); // everything is on the first disk
            end.extend(numbers.concat());
            end.extend(b"PK\x06\x07\0\0\0\0");
            end.extend((start + bytes).to_le_bytes());
            end.extend(1_u32.to_le_bytes()); // there is one disk
        }
        end.extend(b"PK\x05\x06\0\0\0\0");
        end.extend([some, some].map(u16::to_le_bytes).concat());
        end.extend([short(bytes), short(start)].map(u32::to_le_bytes).concat());
        end.extend([0; 2]); // no comment
        Ok(Cursor::new(self.waiting).chain(list).chain(Cursor::new(end)))
    }

    fn put(&mut self, parts: &[&[u8]]) {
        for part in parts {
            self.waiting.extend_from_slice(part);
            self.bytes += part.len() as u64;
        }
    }
}

impl Entry {
    fn is_long(&self) -> bool {
        short(self.bytes) == u32::MAX
    }

    /// This is the same before the file and in the list.
    fn head(&self, checksum: u32, size: u32, more: &[u8]) -> io::Result<Vec<u8>> {
        let version =
            if self.is_long() || short(self.position) == u32::MAX { LONG } else { NORMAL };
        let flags = if self.bytes == 0 { UTF8 } else { UTF8 | CHECKSUM_LATER };
        let [time, date] = self.time();
        let length = |bytes: &[u8]| u16::try_from(bytes.len()).map_err(io::Error::other);
        let lengths = [length(self.path.as_bytes())?, length(more)?];
        // 0: it is not made smaller
        let first = [version, flags, 0, time, date].map(u16::to_le_bytes).concat();
        let numbers = [checksum, size, size].map(u32::to_le_bytes).concat();
        Ok([first, numbers, lengths.map(u16::to_le_bytes).concat()].concat())
    }

    /// For Windows. It knows only two seconds, and no time zone, so it can be some hours wrong.
    fn time(&self) -> [u16; 2] {
        let at = self.changed_at;
        let years = u16::try_from(at.year() - 1980).ok().filter(|years| *years < 128);
        // The first day that a zip knows.
        let Some(years) = years else { return [0, 1 << 5 | 1] };
        let [hour, minute, second] = [at.hour(), at.minute(), at.second()].map(u16::from);
        let [month, day] = [u8::from(at.month()), at.day()].map(u16::from);
        [hour << 11 | minute << 5 | (second / 2), years << 9 | month << 5 | day]
    }

    /// For everything else.
    fn exact_time(&self) -> Vec<u8> {
        let at = i32::try_from(self.changed_at.unix_timestamp());
        at.map_or(vec![], |at| [&b"UT\x05\0\x01"[..], &at.to_le_bytes()].concat())
    }
}

/// Numbers that do not fit into their place. That one says "look here" then.
fn long(numbers: &[u64]) -> Vec<u8> {
    let numbers: Vec<_> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
    let length = u16::try_from(numbers.len()).unwrap_or_default();
    [&1_u16.to_le_bytes()[..], &length.to_le_bytes(), &numbers].concat()
}

fn short(number: u64) -> u32 {
    number.try_into().unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Seek, SeekFrom, Write};

    use time::macros::datetime;
    use zip::ZipArchive;

    use super::*;

    const DAY: OffsetDateTime = datetime!(2026-12-26 20:10:31 UTC);

    fn file() -> fs::File {
        let path = std::env::temp_dir().join(crate::key::new().unwrap());
        let file = fs::File::create_new(&path)
            .and_then(|_| fs::File::options().read(true).write(true).open(&path));
        fs::remove_file(path).unwrap();
        file.unwrap()
    }

    async fn add(zip: &mut Zip, path: &str, bytes: &[u8]) {
        let mut entry = zip.begin(path.to_owned(), DAY, bytes.len() as u64).unwrap();
        for piece in bytes.chunks(3) {
            zip.write(&mut entry, piece);
        }
        zip.end(entry).await.unwrap();
    }

    #[tokio::test]
    async fn another_library_can_read_it() {
        let mut zip = Zip::new(file().into());
        add(&mut zip, "صور/", b"").await;
        add(&mut zip, "صور/boat.txt", b"a small boat").await;
        let mut bytes = zip.take(1).unwrap();
        assert!(zip.take(1).is_none());
        add(&mut zip, "empty", b"").await;
        zip.finish().await.unwrap().read_to_end(&mut bytes).await.unwrap();

        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut all = Vec::new();
        for n in 0..zip.len() {
            let mut file = zip.by_index(n).unwrap();
            let time = file.last_modified().unwrap();
            assert_eq!((time.year(), time.hour(), time.second()), (2026, 20, 30));
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap(); // this looks at the checksum too
            all.push((file.name().unwrap().into_owned(), file.is_dir(), text));
        }
        let wanted =
            [("صور/", true, ""), ("صور/boat.txt", false, "a small boat"), ("empty", false, "")];
        assert_eq!(
            all,
            wanted.map(|(name, is_dir, text)| (name.to_owned(), is_dir, text.to_owned()))
        );
    }

    /// From 4 GB and from 65,535 files on, a zip needs longer numbers.
    #[tokio::test]
    async fn very_long_and_very_many() {
        let hole = 5_000_000_000;
        let mut zip = Zip::new(file().into());
        add(&mut zip, "first", b"1").await;
        let start = zip.take(0).unwrap();
        // As if a big file came here, but nobody has to wait for it.
        zip.bytes += hole;
        for n in 0..70_000 {
            add(&mut zip, &n.to_string(), b"").await;
        }
        add(&mut zip, "last", b"2").await;
        let mut end = Vec::new();
        zip.finish().await.unwrap().read_to_end(&mut end).await.unwrap();

        let mut file = file();
        file.write_all(&start).unwrap();
        file.seek(SeekFrom::Current(i64::try_from(hole).unwrap())).unwrap();
        file.write_all(&end).unwrap();
        let mut zip = ZipArchive::new(file).unwrap();
        assert_eq!(zip.len(), 70_002);
        for (name, wanted) in [("first", "1"), ("69999", ""), ("last", "2")] {
            let mut text = String::new();
            zip.by_name(name).unwrap().read_to_string(&mut text).unwrap();
            assert_eq!(text, wanted);
        }
    }

    #[tokio::test]
    async fn a_file_that_is_too_short() {
        let mut zip = Zip::new(file().into());
        let entry = zip.begin("a".to_owned(), DAY, 2).unwrap();
        assert!(zip.end(entry).await.is_err());
    }
}
