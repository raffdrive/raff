//! What Raff can make again at any time from the files: small pictures, and the words of all
//! files. It does not belong in a backup, and whoever deletes it only has to wait a while.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::PathBuf;

use crate::disk::{blocking, cannot_use, has_room, hex};
use crate::key;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// For a row or a tile.
    Small,
    /// For the whole screen.
    Large,
    /// 50 moments of a film on one picture. It is only made when somebody watches the film.
    Scenes,
    /// A document of Office as a PDF. It is only made when somebody opens it.
    Pages,
}

#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
    /// So many bytes stay free on its disk.
    keep_free: u64,
}

/// The folder for pictures that are not whole yet.
const NEW: &str = "new";

impl Cache {
    pub fn new(root: PathBuf, keep_free: u64) -> Self {
        Self { root, keep_free }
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

    /// Somebody deleted it while we were running.
    pub fn has_words(&self) -> bool {
        fs::read_dir(self.words()).is_ok_and(|mut files| files.next().is_some())
    }

    /// The same bytes have the same picture, in whichever drive they are.
    fn path(&self, hash: &[u8], size: Size) -> PathBuf {
        let name = hex(hash);
        let ending = match size {
            Size::Small => "small.webp",
            Size::Large => "large.webp",
            Size::Scenes => "scenes.webp",
            Size::Pages => "pdf",
        };
        let folder = self.root.join("pictures").join(name.get(..2).unwrap_or_default());
        folder.join(format!("{name}.{ending}"))
    }

    pub async fn save(&self, hash: &[u8], size: Size, picture: Vec<u8>) -> io::Result<()> {
        let path = self.path(hash, size);
        let new = self.root.join(NEW).join(key::new()?);
        blocking(move || {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            // Nobody ever gets half of it, and if the disk is full, nothing stays.
            let saved = fs::write(&new, picture).and_then(|()| fs::rename(&new, path));
            saved.inspect_err(|_| drop(fs::remove_file(new)))
        })
        .await
    }

    /// Nothing if it is not there, or if only a part of it came to the disk before a power cut.
    pub async fn picture(&self, hash: &[u8], size: Size) -> io::Result<Option<Vec<u8>>> {
        let path = self.path(hash, size);
        match blocking(move || fs::read(path)).await {
            Ok(picture) => Ok(is_whole(&picture, size).then_some(picture)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub async fn remove(&self, hash: &[u8]) -> io::Result<()> {
        let all =
            [Size::Small, Size::Large, Size::Scenes, Size::Pages].map(|size| self.path(hash, size));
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

/// A WebP says how long it is: "RIFF", then the number of bytes after that. A PDF says where it ends.
fn is_whole(webp: &[u8], size: Size) -> bool {
    if size == Size::Pages {
        return webp.trim_ascii_end().ends_with(b"%%EOF");
    }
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
        assert_eq!(cache.picture(&hash, Size::Small).await.unwrap(), Some(webp.clone()));

        cache.save(&hash, Size::Small, webp[..9].to_vec()).await.unwrap();
        assert_eq!(cache.picture(&hash, Size::Small).await.unwrap(), None);
        cache.remove(&hash).await.unwrap();
        cache.remove(&hash).await.unwrap(); // it may be gone already
        fs::remove_dir_all(folder).unwrap();

        let error = Cache::new("/proc/no".into(), 0).prepare().await.unwrap_err();
        assert!(error.to_string().starts_with("cannot use the folder \"/proc/no\""), "{error}");
    }
}
