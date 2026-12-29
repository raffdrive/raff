//! What Raff can make again at any time from the files: small pictures, and the words of all
//! files. It does not belong in a backup, and whoever deletes it only has to wait a while.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::disk::{blocking, cannot_use, has_room, hex};
use crate::key;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    /// For a row or a tile.
    Small,
    /// For the whole screen.
    Large,
    /// 50 moments of a film on one picture. It is only made when somebody watches the film.
    Scenes,
    /// A document of Office as a PDF. It is only made when somebody opens it.
    Pages,
    /// The first sheet of a table, as somebody sees it who opens it.
    Table,
    /// Its first lines, for a phone.
    ShortTable,
}

const ALL: [Size; 6] =
    [Size::Small, Size::Large, Size::Scenes, Size::Pages, Size::Table, Size::ShortTable];

/// What could not be made is not tried again for so long.
const HOPELESS: Duration = Duration::from_mins(10);

/// Of which file, and since when.
type Hopeless = HashMap<(Vec<u8>, Size), Instant>;

#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
    /// So many bytes stay free on its disk.
    keep_free: u64,
    hopeless: Arc<Mutex<Hopeless>>,
}

/// How many bytes each part of it needs.
#[derive(Debug, Clone, Copy)]
pub struct Needs {
    pub pictures: u64,
    pub words: u64,
    pub meanings: u64,
}

/// The folder for pictures that are not whole yet.
const NEW: &str = "new";

impl Cache {
    pub fn new(root: PathBuf, keep_free: u64) -> Self {
        Self { root, keep_free, hopeless: Arc::default() }
    }

    /// Before anything is kept. Without it, everything else in Raff still works.
    pub async fn prepare(&self) -> io::Result<()> {
        let (words, new) = (self.words(), self.root.join(NEW));
        let prepare = move || {
            fs::create_dir_all(words)?;
            fs::create_dir_all(&new)?;
            for left in fs::read_dir(new)? {
                fs::remove_file(left?.path())?; // half a picture, from before a crash
            }
            Ok(())
        };
        let prepared = blocking(prepare).await;
        prepared.map_err(|error| io::Error::new(error.kind(), cannot_use(&self.root, &error)))
    }

    pub fn has_room(&self) -> io::Result<bool> {
        has_room(&self.root, self.keep_free)
    }

    /// The folder of the search.
    pub fn words(&self) -> PathBuf {
        self.root.join("words")
    }

    /// The folder of what the files are about.
    pub fn meanings(&self) -> PathBuf {
        self.root.join("meanings")
    }

    /// Somebody deleted it while we were running.
    pub fn has_words(&self) -> bool {
        fs::read_dir(self.words()).is_ok_and(|mut files| files.next().is_some())
    }

    /// This looks at every file, so it can take some seconds.
    pub async fn needs(&self) -> io::Result<Needs> {
        let (pictures, words, meanings) = (self.pictures(), self.words(), self.meanings());
        let needs = move || {
            let (words, meanings) = (bytes_in(&words)?, bytes_in(&meanings)?);
            Ok(Needs { pictures: bytes_in(&pictures)?, words, meanings })
        };
        blocking(needs).await
    }

    fn pictures(&self) -> PathBuf {
        self.root.join("pictures")
    }

    /// The same bytes have the same picture, in whichever drive they are.
    fn path(&self, hash: &[u8], size: Size) -> PathBuf {
        let name = hex(hash);
        let ending = match size {
            Size::Small => "small.webp",
            Size::Large => "large.webp",
            Size::Scenes => "scenes.webp",
            Size::Pages => "pdf",
            Size::Table => "table.gz",
            Size::ShortTable => "short.gz",
        };
        let folder = self.pictures().join(name.get(..2).unwrap_or_default());
        folder.join(format!("{name}.{ending}"))
    }

    pub async fn save(
        &self,
        hash: &[u8],
        size: Size,
        picture: impl AsRef<[u8]> + Send + 'static,
    ) -> io::Result<()> {
        let path = self.path(hash, size);
        let new = self.root.join(NEW).join(key::new()?);
        blocking(move || {
            // Somebody may have deleted everything while we were running.
            for folder in [path.parent(), new.parent()].into_iter().flatten() {
                fs::create_dir_all(folder)?;
            }
            // Nobody ever gets half of it, and if the disk is full, nothing stays.
            let saved = fs::write(&new, picture).and_then(|()| {
                // One can see at a small picture whether it is whole. There are too many of them to
                // wait for the disk each time.
                if !matches!(size, Size::Small | Size::Large) {
                    File::open(&new)?.sync_all()?;
                }
                fs::rename(&new, path)
            });
            saved.inspect_err(|_| drop(fs::remove_file(new)))
        })
        .await
    }

    /// Nothing if it is not there, or if only a part of it came to the disk before a power cut.
    pub async fn picture(&self, hash: &[u8], size: Size) -> io::Result<Option<Vec<u8>>> {
        let path = self.path(hash, size);
        match blocking(move || fs::read(path)).await {
            Ok(picture) => Ok(is_whole(&picture).then_some(picture)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// All others are too big to be in memory for everybody who takes them slowly.
    pub async fn open(&self, hash: &[u8], size: Size) -> io::Result<Option<(File, u64)>> {
        let path = self.path(hash, size);
        let open = move || {
            let file = File::open(path)?;
            let bytes = file.metadata()?.len();
            Ok((file, bytes))
        };
        match blocking(open).await {
            Ok(file) => Ok(Some(file)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// It could not be made. A broken file would otherwise keep the server busy again and again.
    pub fn give_up(&self, hash: &[u8], size: Size) {
        let mut hopeless = self.hopeless.lock().unwrap_or_else(PoisonError::into_inner);
        hopeless.retain(|_, since| since.elapsed() < HOPELESS);
        hopeless.insert((hash.into(), size), Instant::now());
    }

    pub fn is_hopeless(&self, hash: &[u8], size: Size) -> bool {
        let hopeless = self.hopeless.lock().unwrap_or_else(PoisonError::into_inner);
        hopeless.get(&(hash.into(), size)).is_some_and(|since| since.elapsed() < HOPELESS)
    }

    pub async fn remove(&self, hash: &[u8]) -> io::Result<()> {
        let all = ALL.map(|size| self.path(hash, size));
        blocking(move || {
            for path in all {
                match fs::remove_file(path) {
                    Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                    _ => {}
                }
            }
            Ok(())
        })
        .await
    }
}

/// What is gone in the meantime needs nothing.
fn bytes_in(folder: &Path) -> io::Result<u64> {
    let gone = |error: io::Error| match error.kind() {
        ErrorKind::NotFound => Ok(0),
        _ => Err(error),
    };
    let files = match fs::read_dir(folder) {
        Ok(files) => files,
        Err(error) => return gone(error),
    };
    files
        .map(|file| {
            let file = file?;
            if file.file_type()?.is_dir() {
                return bytes_in(&file.path());
            }
            file.metadata().map(|about| about.len()).or_else(gone)
        })
        .sum()
}

/// A WebP says how long it is: "RIFF", then the number of bytes after that.
fn is_whole(webp: &[u8]) -> bool {
    let length = webp.get(4..8).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
    webp.starts_with(b"RIFF") && length.is_some_and(|length| length as usize + 8 == webp.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn half_a_picture_is_no_picture() {
        let folder = std::env::temp_dir().join(key::new().unwrap());
        let cache = Cache::new(folder.clone(), 0);
        cache.prepare().await.unwrap();
        let (hash, webp) = ([7; 32], b"RIFF\x04\0\0\0WEBP".to_vec());
        assert_eq!(cache.picture(&hash, Size::Small).await.unwrap(), None);
        cache.save(&hash, Size::Small, webp.clone()).await.unwrap();
        assert_eq!(cache.picture(&hash, Size::Small).await.unwrap(), Some(webp.clone()));
        assert_eq!(cache.picture(&hash, Size::Large).await.unwrap(), None);

        // What cannot be saved leaves nothing behind.
        fs::create_dir(cache.path(&hash, Size::Large)).unwrap();
        cache.save(&hash, Size::Large, webp.clone()).await.unwrap_err();
        assert_eq!(fs::read_dir(folder.join("new")).unwrap().count(), 0);
        fs::remove_dir(cache.path(&hash, Size::Large)).unwrap();

        fs::write(folder.join("new/half"), "RIFF").unwrap();
        cache.prepare().await.unwrap();
        assert!(!folder.join("new/half").exists());
        fs::write(cache.words().join("some"), "words").unwrap();
        let needs = cache.needs().await.unwrap();
        assert_eq!((needs.pictures, needs.words, needs.meanings), (12, 5, 0));
        assert_eq!(cache.picture(&hash, Size::Small).await.unwrap(), Some(webp.clone()));

        cache.save(&hash, Size::Small, webp[..9].to_vec()).await.unwrap();
        assert_eq!(cache.picture(&hash, Size::Small).await.unwrap(), None);
        cache.remove(&hash).await.unwrap();
        cache.remove(&hash).await.unwrap(); // it may be gone already
        fs::remove_dir_all(&folder).unwrap();
        cache.save(&hash, Size::Small, webp).await.unwrap(); // also when somebody deleted it all
        fs::remove_dir_all(folder).unwrap();

        let error = Cache::new("/proc/no".into(), 0).prepare().await.unwrap_err();
        assert!(error.to_string().starts_with("cannot use the folder \"/proc/no\""), "{error}");
    }
}
