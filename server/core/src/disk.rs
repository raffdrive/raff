//! The files on the disk. Each is written once, in one go or in pieces, and never changed after
//! that. Many small files share one tar file, so the disk has to confirm only once for all of them.
//!
//! "Saved" is only said after the disk has confirmed the bytes and the name of the file.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use sha2::digest::common::hazmat::SerializableState;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::Mutex;
use tokio::task::spawn_blocking;

use crate::key;

/// Bytes wait in memory until there are this many. An upload never needs more than twice as much.
const PIECE: usize = 128 * 1024;
/// A tar file consists of blocks of this size.
const BLOCK: usize = 512;

/// In bytes.
pub struct Room {
    /// What still fits. The part that has to stay free is no room.
    pub free: u64,
    /// The whole disk.
    pub all: u64,
}

/// The folder for all files.
#[derive(Clone)]
pub struct Disk {
    root: PathBuf,
    /// So many bytes stay free. A full disk would stop the database too.
    keep_free: u64,
    /// The newest folder that the disk has confirmed. There is one for every day.
    confirmed: Arc<Mutex<PathBuf>>,
}

/// Where the bytes of one file are, and their fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub hash: [u8; 32],
    pub bytes: u64,
    /// Where it starts in the file on the disk.
    pub position: u64,
}

impl Disk {
    pub fn open(data: &Path, keep_free: u64) -> io::Result<Self> {
        let root = data.join("files");
        match fs::create_dir(&root) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => confirm_names(data)?, // also if another Raff made it just now
        }
        Ok(Self { root, keep_free, confirmed: Arc::default() })
    }

    /// Do so many bytes still fit?
    pub fn has_room(&self, bytes: u64) -> io::Result<bool> {
        has_room(&self.root, bytes.saturating_add(self.keep_free))
    }

    /// How much room there is for files.
    pub async fn room(&self) -> io::Result<Room> {
        let (root, keep_free) = (self.root.clone(), self.keep_free);
        blocking(move || {
            let disk = rustix::fs::statvfs(&root)?;
            let bytes = |blocks: u64| blocks.saturating_mul(disk.f_frsize);
            let free = bytes(disk.f_bavail).saturating_sub(keep_free);
            Ok(Room { free, all: bytes(disk.f_blocks) })
        })
        .await
    }

    /// Begins a new file. `path` is a folder and a name, such as `2026-12-26/some-name.tar`.
    pub async fn create(&self, path: &str) -> io::Result<Writer> {
        let path = self.root.join(path);
        let folder = path.parent().unwrap_or(&self.root).to_owned();
        // Whoever comes second waits too. Otherwise they could promise a file in a folder that is
        // gone after a power cut.
        let mut confirmed = self.confirmed.lock().await;
        if *confirmed != folder {
            let (root, new) = (self.root.clone(), folder.clone());
            blocking(move || fs::create_dir_all(new).and_then(|()| confirm_names(&root))).await?;
            confirmed.clone_from(&folder);
        }
        drop(confirmed);
        let file = blocking(move || OpenOptions::new().write(true).create_new(true).open(path));
        Writer::new(file.await?, 0, Some(folder))
    }

    /// Goes on with a file. Of what it has, only the first `bytes` count: after a crash there can
    /// be more. An error of the kind `WouldBlock` means that somebody else is still writing, and
    /// `NotFound` or `UnexpectedEof` that they are not here, as after a restore from a backup.
    pub async fn go_on(&self, path: &str, bytes: u64) -> io::Result<Writer> {
        let path = self.root.join(path);
        let file = blocking(move || OpenOptions::new().write(true).open(path)).await?;
        let writer = Writer::new(file, bytes, None)?;
        let file = writer.file.clone();
        blocking(move || {
            if file.0.metadata()?.len() < bytes {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            file.0.set_len(bytes)
        })
        .await?;
        Ok(writer)
    }

    /// Reads one part of a file.
    pub async fn read(
        &self,
        path: &str,
        from: u64,
        bytes: u64,
    ) -> io::Result<impl AsyncRead + use<>> {
        let path = self.root.join(path);
        let open = move || {
            let mut file = File::open(path)?;
            file.seek(SeekFrom::Start(from)).map(|_| file)
        };
        Ok(tokio::fs::File::from_std(blocking(open).await?).take(bytes))
    }

    /// A file of its own for somebody we do not trust: this content, and nothing else that is stored
    /// next to it. What is in a tar file is copied into memory for that; it is never big.
    pub async fn alone(&self, path: &str, from: u64, bytes: u64) -> io::Result<File> {
        let path = self.root.join(path);
        blocking(move || {
            let mut file = File::open(path)?;
            if file.metadata()?.len() < from + bytes {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if from == 0 {
                return Ok(file);
            }
            file.seek(SeekFrom::Start(from))?;
            let memory = rustix::fs::memfd_create("one file", rustix::fs::MemfdFlags::CLOEXEC)?;
            let mut alone = File::from(memory);
            io::copy(&mut file.take(bytes), &mut alone)?;
            alone.rewind()?;
            Ok(alone)
        })
        .await
    }

    /// An empty file without a name, for a moment. It goes away by itself, also after a crash.
    pub async fn scratch(&self) -> io::Result<tokio::fs::File> {
        let path = self.root.with_file_name(format!("scratch-{}", key::new()?));
        let open = move || {
            let file = OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
            fs::remove_file(path).map(|()| file)
        };
        Ok(blocking(open).await?.into())
    }

    /// Reads a content from the disk again. Is it still what was saved?
    pub async fn is_intact(&self, path: &str, content: &Content) -> io::Result<bool> {
        let mut file = self.read(path, content.position, content.bytes).await?;
        let mut fingerprint = Fingerprint::default();
        let mut piece = Vec::with_capacity(PIECE);
        while file.read_buf(&mut piece).await? > 0 {
            fingerprint.add(&piece);
            piece.clear();
        }
        Ok(fingerprint.finish() == content.hash)
    }

    /// Copies a content into a normal file. Says whether it is still what was saved.
    pub async fn copy_out(
        &self,
        path: &str,
        content: Content,
        to: PathBuf,
        changed_at: SystemTime,
    ) -> io::Result<bool> {
        let path = self.root.join(path);
        blocking(move || {
            let mut old = File::open(path)?;
            old.seek(SeekFrom::Start(content.position))?;
            let mut old = BufReader::with_capacity(PIECE, old.take(content.bytes));
            let mut new = File::create_new(to)?;
            let mut hash = Sha256::new();
            loop {
                let piece = old.fill_buf()?;
                if piece.is_empty() {
                    break;
                }
                hash.update(piece);
                new.write_all(piece)?;
                let bytes = piece.len();
                old.consume(bytes);
            }
            new.set_modified(changed_at)?;
            Ok(<[u8; 32]>::from(hash.finalize()) == content.hash)
        })
        .await
    }

    pub fn has(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }

    /// The folder of every day.
    pub async fn days(&self) -> io::Result<Vec<String>> {
        self.names("").await
    }

    /// Everything in the folder of one day, as paths.
    pub async fn of_day(&self, day: &str) -> io::Result<Vec<String>> {
        let names = self.names(day).await?;
        Ok(names.into_iter().map(|name| format!("{day}/{name}")).collect())
    }

    async fn names(&self, folder: &str) -> io::Result<Vec<String>> {
        let folder = self.root.join(folder);
        blocking(move || {
            let names = fs::read_dir(folder)?;
            names.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned())).collect()
        })
        .await
    }

    /// Deletes a file, and waits until the disk has confirmed that. Otherwise it can come back after
    /// a power cut, when the database has forgotten it already. If it is gone, that is fine.
    pub async fn remove(&self, path: &str) -> io::Result<()> {
        let path = self.root.join(path);
        blocking(move || match fs::remove_file(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
            Ok(()) => path.parent().map_or(Ok(()), confirm_names),
        })
        .await
    }
}

/// Writes one file. While it is open, nobody else can write to the same one.
pub struct Writer {
    file: Arc<Mine>,
    /// The folder it is in, until the disk has confirmed the name too.
    folder: Option<PathBuf>,
    /// So many bytes are with the system already.
    written: u64,
    /// And these come after them.
    waiting: Vec<u8>,
    /// After an error nobody knows what the disk has, so it never confirms anything again.
    is_broken: bool,
}

/// A file that nobody else may write to. A program that starts right now has a copy of it for a
/// moment, so closing it is not enough to let the next one in.
struct Mine(File);

impl Drop for Mine {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Writer {
    fn new(file: File, written: u64, folder: Option<PathBuf>) -> io::Result<Self> {
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(io::ErrorKind::WouldBlock.into()),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let file = Arc::new(Mine(file));
        Ok(Self { file, folder, written, waiting: Vec::new(), is_broken: false })
    }

    /// How long the file is now.
    pub fn bytes(&self) -> u64 {
        self.written + self.waiting.len() as u64
    }

    /// Something went wrong, so nothing more can be confirmed.
    pub fn is_broken(&self) -> bool {
        self.is_broken
    }

    pub async fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        for piece in bytes.chunks(PIECE) {
            self.waiting.extend_from_slice(piece);
            if self.waiting.len() >= PIECE {
                self.hand_over().await?;
            }
        }
        Ok(())
    }

    /// Fills in something that was left open before.
    async fn fill_in(&mut self, at: u64, bytes: [u8; BLOCK]) -> io::Result<()> {
        let waiting = at.checked_sub(self.written).and_then(|at| usize::try_from(at).ok());
        match waiting.and_then(|at| self.waiting.get_mut(at..at + BLOCK)) {
            Some(place) => {
                place.copy_from_slice(&bytes);
                Ok(())
            }
            None => {
                let file = self.file.clone();
                self.work(move || file.0.write_all_at(&bytes, at)).await
            }
        }
    }

    async fn hand_over(&mut self) -> io::Result<()> {
        let (file, at, bytes) =
            (self.file.clone(), self.written, std::mem::take(&mut self.waiting));
        self.written += bytes.len() as u64;
        let write = move || {
            file.0.write_all_at(&bytes, at)?;
            let mut bytes = bytes;
            bytes.clear(); // its memory is used again
            Ok(bytes)
        };
        self.waiting = self.work(write).await?;
        Ok(())
    }

    async fn work<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        if std::mem::replace(&mut self.is_broken, true) {
            return Err(io::Error::other("something went wrong with this file before"));
        }
        let done = blocking(work).await?;
        self.is_broken = false;
        Ok(done)
    }

    /// Waits until the disk has confirmed everything. Only then may anybody say "saved".
    pub async fn confirm(&mut self) -> io::Result<()> {
        self.hand_over().await?;
        let (file, folder) = (self.file.clone(), self.folder.take());
        let confirm = move || {
            file.0.sync_all()?;
            folder.map_or(Ok(()), |folder| confirm_names(&folder))
        };
        self.work(confirm).await
    }
}

/// A tar file with many small files in it. Each has its fingerprint as its name, so even without
/// the database nothing is lost.
pub struct Pack {
    writer: Writer,
    /// Where the header of the open file goes, and its fingerprint so far.
    open: Option<(u64, Sha256)>,
}

impl Pack {
    pub fn new(writer: Writer) -> Self {
        Self { writer, open: None }
    }

    /// Adds bytes to the open file, or begins one.
    pub async fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.open.is_none() {
            // Its fingerprint and length are only known at the end.
            self.open = Some((self.writer.bytes(), Sha256::new()));
            self.writer.write(&[0; BLOCK]).await?;
        }
        if let Some((_, hash)) = &mut self.open {
            hash.update(bytes);
        }
        self.writer.write(bytes).await
    }

    /// Ends the open file.
    pub async fn end_file(&mut self) -> io::Result<Content> {
        self.write(&[]).await?; // an empty file is a file too
        let (header_at, hash) = self.open.take().ok_or(io::ErrorKind::InvalidInput)?;
        let hash: [u8; 32] = hash.finalize().into();
        let position = header_at + BLOCK as u64;
        let bytes = self.writer.bytes() - position;
        self.writer.fill_in(header_at, header(&hash, bytes)?).await?;
        let rest = self.writer.bytes().next_multiple_of(BLOCK as u64) - self.writer.bytes();
        self.writer.write(&vec![0; usize::try_from(rest).unwrap_or(0)]).await?;
        Ok(Content { hash, bytes, position })
    }

    /// Copies a file that is on the disk already. Says what it really was, or nothing if the disk
    /// cannot read it any more.
    pub async fn copy(
        &mut self,
        disk: &Disk,
        path: &str,
        position: u64,
        bytes: u64,
    ) -> io::Result<Option<Content>> {
        let mut piece = Vec::with_capacity(PIECE);
        let Ok(mut old) = disk.read(path, position, bytes).await else { return Ok(None) };
        while let Ok(1..) = old.read_buf(&mut piece).await {
            self.write(&piece).await?;
            piece.clear();
        }
        self.end_file().await.map(Some)
    }

    /// Waits until the disk has confirmed everything, and says how long the tar file is.
    pub async fn confirm(mut self) -> io::Result<u64> {
        self.writer.write(&[0; 2 * BLOCK]).await?; // the end of a tar file
        self.writer.confirm().await?;
        Ok(self.writer.bytes())
    }
}

fn header(hash: &[u8; 32], bytes: u64) -> io::Result<[u8; BLOCK]> {
    let mut header = tar::Header::new_ustar();
    header.set_path(hex(hash))?;
    header.set_size(bytes);
    header.set_mode(0o644);
    header.set_mtime(0);
    header.set_cksum();
    Ok(*header.as_bytes())
}

/// As `sha256sum` shows it.
pub fn hex(hash: &[u8]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The fingerprint of something that arrives in pieces, maybe over days.
#[derive(Default, Clone)]
pub struct Fingerprint(Sha256);

impl Fingerprint {
    pub fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn finish(self) -> [u8; 32] {
        self.0.finalize().into()
    }

    /// To go on later, even after a restart.
    pub fn pause(&self) -> Vec<u8> {
        self.0.serialize().to_vec()
    }

    /// Nothing if it comes from a version of Raff that did it in another way.
    pub fn go_on(paused: &[u8]) -> Option<Self> {
        Sha256::deserialize(paused.try_into().ok()?).ok().map(Self)
    }
}

/// For the person who set up this server.
pub fn cannot_use(folder: &Path, error: &io::Error) -> String {
    let why = match error.kind() {
        io::ErrorKind::PermissionDenied => {
            ". It has to belong to the user RAFF_USER, see docs/install.md"
        }
        _ => "",
    };
    format!("cannot use the folder {folder:?}: {error}{why}")
}

pub(crate) fn has_room(folder: &Path, bytes: u64) -> io::Result<bool> {
    let disk = rustix::fs::statvfs(folder)?;
    Ok(disk.f_bavail.saturating_mul(disk.f_frsize) >= bytes)
}

/// Asks the disk to confirm the names in a folder. Without it a new file can be gone after a power
/// cut, even if its bytes are safe.
fn confirm_names(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// Disks are slow, so nobody else may have to wait for them.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    spawn_blocking(work).await.map_err(io::Error::other)?
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn disk() -> (PathBuf, Disk) {
        let folder = std::env::temp_dir().join(crate::key::new().unwrap());
        fs::create_dir(&folder).unwrap();
        (folder.clone(), Disk::open(&folder, 0).unwrap())
    }

    #[test]
    fn several_can_open_a_new_one_together() {
        for _ in 0..50 {
            let folder = std::env::temp_dir().join(crate::key::new().unwrap());
            fs::create_dir(&folder).unwrap();
            let start = std::sync::Barrier::new(4);
            std::thread::scope(|all| {
                for _ in 0..4 {
                    all.spawn(|| {
                        start.wait();
                        Disk::open(&folder, 0).map(drop).unwrap();
                    });
                }
            });
            fs::remove_dir_all(folder).unwrap();
        }
    }

    /// Different bytes for every length.
    fn some(bytes: usize) -> Vec<u8> {
        (0..bytes).map(|n| (n * 31 + bytes) as u8).collect()
    }

    async fn read(disk: &Disk, path: &str, content: &Content) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut file = disk.read(path, content.position, content.bytes).await.unwrap();
        file.read_to_end(&mut bytes).await.unwrap();
        bytes
    }

    #[tokio::test]
    async fn many_small_files_in_one() {
        let (folder, disk) = disk();
        let mut pack = Pack::new(disk.create("2026-12-26/a.tar").await.unwrap());
        // Around the size of a block, and more than what waits in memory.
        let files = [0, 1, 511, 512, 513, 100_000, PIECE - 1, PIECE, 3 * PIECE + 7, 5].map(some);
        let mut contents = Vec::new();
        for file in &files {
            for piece in file.chunks(50_000) {
                pack.write(piece).await.unwrap();
            }
            contents.push(pack.end_file().await.unwrap());
        }
        let bytes = pack.confirm().await.unwrap();
        let path = folder.join("files/2026-12-26/a.tar");
        assert_eq!(fs::metadata(&path).unwrap().len(), bytes);

        for (file, content) in files.iter().zip(&contents) {
            assert_eq!(read(&disk, "2026-12-26/a.tar", content).await, *file);
            assert!(disk.is_intact("2026-12-26/a.tar", content).await.unwrap());
            let copy = folder.join(content.bytes.to_string());
            let when = SystemTime::UNIX_EPOCH;
            let copied = disk.copy_out("2026-12-26/a.tar", content.clone(), copy.clone(), when);
            assert!(copied.await.unwrap());
            assert_eq!(fs::read(&copy).unwrap(), *file);
            assert_eq!(fs::metadata(&copy).unwrap().modified().unwrap(), when);
        }
        assert_eq!(disk.days().await.unwrap(), ["2026-12-26"]);
        assert_eq!(disk.of_day("2026-12-26").await.unwrap(), ["2026-12-26/a.tar"]);
        // Any other program can read it, and the names say what must be inside.
        let run = |command: &mut Command| {
            let output = command.current_dir(&folder).output().unwrap();
            assert!(output.status.success() && output.stderr.is_empty(), "{output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        run(Command::new("tar").arg("-xf").arg(&path));
        let names = contents.iter().map(|content| hex(&content.hash));
        for line in run(Command::new("sha256sum").args(names)).lines() {
            let (hash, name) = line.split_once("  ").unwrap();
            assert_eq!(hash, name);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn a_file_of_its_own_has_nothing_of_the_others() {
        let (folder, disk) = disk();
        fs::write(folder.join("files/two"), b"onetwo").unwrap();
        let mut two = disk.alone("two", 3, 3).await.unwrap();
        two.rewind().unwrap();
        assert_eq!(io::read_to_string(two).unwrap(), "two");
        assert_eq!(io::read_to_string(disk.alone("two", 0, 6).await.unwrap()).unwrap(), "onetwo");
        // The disk lost the end of it.
        for (from, bytes) in [(3, 4), (0, 7), (9, 1)] {
            let error = disk.alone("two", from, bytes).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn a_big_file_goes_on_after_a_crash() {
        let (folder, disk) = disk();
        let file = some(5 * PIECE);
        let (first, rest) = file.split_at(2 * PIECE + 9);
        let mut fingerprint = Fingerprint::default();
        let mut writer = disk.create("day/big").await.unwrap();
        writer.write(first).await.unwrap();
        fingerprint.add(first);
        writer.confirm().await.unwrap();
        let paused = fingerprint.pause();
        // Written, but nobody was told that it is safe.
        writer.write(b"half of the next piece").await.unwrap();
        writer.confirm().await.unwrap();
        let busy = disk.go_on("day/big", 7).await.err().unwrap();
        assert_eq!(busy.kind(), io::ErrorKind::WouldBlock, "two at the same time");
        let _copy = writer.file.0.try_clone().unwrap(); // like a program that starts right now
        drop(writer);

        let mut writer = disk.go_on("day/big", first.len() as u64).await.unwrap();
        let mut fingerprint = Fingerprint::go_on(&paused).unwrap();
        writer.write(rest).await.unwrap();
        fingerprint.add(rest);
        writer.confirm().await.unwrap();
        drop(writer);
        let mut content =
            Content { hash: fingerprint.finish(), bytes: file.len() as u64, position: 0 };
        assert_eq!(read(&disk, "day/big", &content).await, file);
        assert!(disk.is_intact("day/big", &content).await.unwrap());

        content.bytes -= 1;
        assert!(!disk.is_intact("day/big", &content).await.unwrap(), "a byte is missing");
        let error = disk.go_on("day/big", 6 * PIECE as u64).await.err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof, "it was never that long");
        assert!(Fingerprint::go_on(b"something else").is_none());
        fs::remove_dir_all(folder).unwrap();
    }

    /// Linux has a file for exactly this: writing to it always fails with "the disk is full".
    #[tokio::test]
    async fn after_an_error_nothing_is_confirmed() {
        let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let mut writer = Writer::new(full, 0, None).unwrap();
        let error = writer.write(&some(PIECE)).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert!(writer.is_broken());
        assert!(writer.confirm().await.is_err(), "the bytes from before are lost");
    }

    #[tokio::test]
    async fn a_file_is_never_written_over() {
        let (folder, disk) = disk();
        disk.create("day/once").await.unwrap().confirm().await.unwrap();
        assert!(disk.create("day/once").await.is_err());
        disk.remove("day/once").await.unwrap();
        disk.remove("day/once").await.unwrap(); // a second time changes nothing
        assert!(disk.read("day/once", 0, 1).await.is_err());
        assert!(disk.has_room(1).unwrap());
        assert!(!disk.has_room(u64::MAX).unwrap());
        assert!(!Disk::open(&folder, u64::MAX).unwrap().has_room(0).unwrap());
        fs::remove_dir_all(folder).unwrap();
    }
}
