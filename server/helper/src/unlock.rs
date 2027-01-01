//! Documents that are locked with a password: of Word, Excel, PowerPoint and LibreOffice.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::File;
use std::io::{Cursor, Read, Seek};

use msoffice_crypto::{Document, classify_from, decrypt_binary_office, decrypt_ooxml};
use odf_crypto::{DecryptError, classify_reader, decrypt};

use crate::Result;
use crate::documents::whole;
use crate::read::{Kind, kind_of};

/// The password comes in the environment. There only we and the administrator can see it, and not
/// everybody who looks at the list of programs.
const PASSWORD: &str = "PASSWORD";
/// Excel takes this one if a table is only protected from changes, and then it never asks for it.
const NOBODY_KNOWS: &str = "VelvetSweatshop";

/// It needs a password, or another one.
#[derive(Debug)]
pub struct Locked;

impl Error for Locked {}

impl Display for Locked {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.write_str("locked with a password")
    }
}

/// The file itself, or what was inside it.
pub trait Input: Read + Seek {}

impl<T: Read + Seek> Input for T {}

pub fn open(file: File) -> Result<Box<dyn Input>> {
    let password = std::env::var(PASSWORD).ok();
    let bytes = match kind_of(&file)? {
        Kind::OldOffice => office(&file, password.as_deref().unwrap_or(NOBODY_KNOWS))?,
        Kind::Zip => libre(&file, password.as_deref())?,
        _ => None,
    };
    Ok(match bytes {
        Some(bytes) => Box::new(Cursor::new(bytes)),
        None => Box::new(file),
    })
}

/// Nothing if it is not locked. Also the new documents are packed like the old ones then.
fn office(file: &File, password: &str) -> Result<Option<Vec<u8>>> {
    let what = classify_from(file);
    if !what.is_encrypted() {
        return Ok(None);
    }
    if !what.is_supported() {
        return Err("locked with something else than a password".into());
    }
    let file = whole(file)?;
    let opened = if what.document == Document::OoxmlPackage {
        decrypt_ooxml(&file, password)
    } else {
        decrypt_binary_office(&file, password)
    };
    match opened {
        Ok(bytes) => Ok(Some(bytes)),
        Err(msoffice_crypto::Error::WrongPassword) => Err(Locked.into()),
        Err(error) => Err(error.into()),
    }
}

fn libre(file: &File, password: Option<&str>) -> Result<Option<Vec<u8>>> {
    // Every other zip is none of its documents.
    if !classify_reader(file).is_ok_and(|what| what.package_encrypted) {
        return Ok(None);
    }
    match decrypt(&whole(file)?, password.ok_or(Locked)?) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(DecryptError::WrongPassword | DecryptError::EmptyPassword) => Err(Locked.into()),
        Err(error) => Err(error.into()),
    }
}
