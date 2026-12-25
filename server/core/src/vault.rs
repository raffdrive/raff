//! Locks small secrets before they go into the database, such as the secret of an SSO. The key is a
//! file next to the data, so whoever steals only the database cannot open them.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use chacha20poly1305::aead::{Aead, Generate, Key, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

const NONCE: usize = 24;

#[derive(Clone)]
pub struct Vault(XChaCha20Poly1305);

impl Vault {
    /// Reads the key in this folder. The first time, it makes one.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let key = match std::fs::read(folder.join("key")) {
            Ok(key) if !key.is_empty() => key,
            _ => make(folder)?,
        };
        let cipher = XChaCha20Poly1305::new_from_slice(&key);
        cipher.map(Self).map_err(|_| io::Error::other("the key has a wrong length"))
    }

    /// `place` says what the secret is for. It opens only with the same place, so nobody can swap
    /// two secrets in the database.
    pub fn lock(&self, place: &str, secret: &str) -> Option<Vec<u8>> {
        let nonce = XNonce::try_generate().ok()?;
        let secret = Payload { msg: secret.as_bytes(), aad: place.as_bytes() };
        Some([nonce.as_slice(), &self.0.encrypt(&nonce, secret).ok()?].concat())
    }

    pub fn unlock(&self, place: &str, locked: &[u8]) -> Option<String> {
        let (nonce, locked) = locked.split_at_checked(NONCE)?;
        let locked = Payload { msg: locked, aad: place.as_bytes() };
        let secret = self.0.decrypt(&XNonce::try_from(nonce).ok()?, locked).ok()?;
        String::from_utf8(secret).ok()
    }
}

fn make(folder: &Path) -> io::Result<Vec<u8>> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false).mode(0o600);
    let mut file = options.open(folder.join("key"))?;
    file.lock()?; // if several Raffs start together, only one makes it
    let mut key = Vec::new();
    file.read_to_end(&mut key)?;
    if key.is_empty() {
        key = Key::<XChaCha20Poly1305>::try_generate().map_err(io::Error::other)?.to_vec();
        file.write_all(&key)?;
        file.sync_all()?;
        File::open(folder)?.sync_all()?;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    use super::Vault;

    #[test]
    fn a_secret_opens_only_with_its_key_and_its_place() {
        let folder = std::env::temp_dir().join(crate::key::new().unwrap());
        std::fs::create_dir(&folder).unwrap();
        let vault = Vault::open(&folder).unwrap();
        let locked = vault.lock("one", "secret").unwrap();
        assert_ne!(locked, vault.lock("one", "secret").unwrap(), "never looks the same");

        // Some people keep it where Raff may only read it.
        std::fs::set_permissions(folder.join("key"), Permissions::from_mode(0o400)).unwrap();
        let same = Vault::open(&folder).unwrap();
        assert_eq!(same.unlock("one", &locked).as_deref(), Some("secret"));
        assert_eq!(same.unlock("two", &locked), None);
        assert_eq!(same.unlock("one", b"short"), None);

        std::fs::set_permissions(folder.join("key"), Permissions::from_mode(0o600)).unwrap();
        std::fs::write(folder.join("key"), [7; 32]).unwrap();
        assert_eq!(Vault::open(&folder).unwrap().unlock("one", &locked), None);
        std::fs::write(folder.join("key"), "half").unwrap();
        assert!(Vault::open(&folder).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
