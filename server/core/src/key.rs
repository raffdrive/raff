//! Secret keys, for example of a logged-in device. Its owner gets the key. We keep only the
//! fingerprint, so whoever steals the database still cannot log in.

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

/// 256 random bits as 43 letters.
pub fn new() -> Result<String, getrandom::Error> {
    let mut bits = [0; 32];
    getrandom::fill(&mut bits)?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bits))
}

/// Short enough to type, such as `3f0a9-c41d7`. Only where the number of tries is limited.
pub fn to_type() -> Result<String, getrandom::Error> {
    let bits = getrandom::u64()?;
    Ok(format!("{:05x}-{:05x}", bits & 0xfffff, bits >> 20 & 0xfffff))
}

/// A quick fingerprint is enough here: nobody can guess 256 random bits. Passwords need a slow one.
pub fn fingerprint(key: &str) -> [u8; 32] {
    Sha256::digest(key).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_are_long_and_never_the_same() {
        let (one, two) = (super::new().unwrap(), super::new().unwrap());
        assert_eq!(one.len(), 43);
        assert_ne!(one, two);
        assert_ne!(super::fingerprint(&one), super::fingerprint(&two));
    }
}
