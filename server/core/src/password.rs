//! Passwords. Checking one is slow on purpose, so somebody who steals the database cannot try many.

use std::{sync::LazyLock, time::Duration};

use tokio::{sync::Semaphore, task::spawn_blocking, time::timeout};

/// Each check needs about 20 MB of memory, so many logins at once wait in line.
static AT_ONCE: Semaphore = Semaphore::const_new(4);

/// How older clouds lock the password of a public link.
const BCRYPT: &str = "$2";

/// Can [`is_right`] check passwords that are locked like this? For those that come from elsewhere.
pub fn is_known(hash: &str) -> bool {
    hash.starts_with(BCRYPT) || hash.starts_with("$argon2")
}

/// What is wrong with a new password? Length is what counts, so there are no rules about symbols.
pub fn problem(password: &str) -> Option<&'static str> {
    match password.chars().count() {
        0..10 => Some("The password needs at least 10 characters."),
        10..=200 => None,
        _ => Some("The password can have at most 200 characters."),
    }
}

/// The form that may be stored. Nothing if too many people are waiting in line.
pub async fn hash(password: String) -> Option<String> {
    slowly(move || password_auth::generate_hash(password)).await
}

/// Is it the right one? Somebody without a password takes just as long, so the time tells nothing.
pub async fn is_right(mut password: String, hash: Option<String>) -> Option<bool> {
    static NOBODY: LazyLock<String> = LazyLock::new(|| password_auth::generate_hash(""));
    if password.len() > 1000 {
        password.clear(); // nobody has one that long, so do not spend time on it
    }
    slowly(move || {
        let known = hash.is_some();
        let hash = hash.as_ref().unwrap_or(&NOBODY);
        let is_right = if hash.starts_with(BCRYPT) {
            bcrypt::verify(password, hash).unwrap_or(false)
        } else {
            password_auth::verify_password(password, hash).is_ok()
        };
        is_right && known
    })
    .await
}

async fn slowly<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let place = timeout(Duration::from_secs(5), AT_ONCE.acquire()).await.ok()?.ok()?;
    let work = move || {
        let _place = place; // kept until the work is done, even if nobody waits for it any more
        work()
    };
    spawn_blocking(work).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_right_one_works() {
        let hash = hash("correct horse".into()).await.unwrap();
        assert!(!hash.contains("horse"));
        assert!(is_right("correct horse".into(), Some(hash.clone())).await.unwrap());
        assert!(!is_right("correct  horse".into(), Some(hash)).await.unwrap());
        assert!(!is_right("".into(), None).await.unwrap(), "nobody has no password");
    }

    #[tokio::test]
    async fn passwords_of_older_clouds_work_too() {
        let bcrypt = bcrypt::hash("boat", 4).unwrap();
        // Written by the `password_hash` of PHP.
        let argon = "$argon2i$v=19$m=1024,t=2,p=1$dFp3ZEZQU3JtM1NRZzVldA$xqfREry69N2SaVTXVFAXCrtKrsvGGO7VMDLGOg8+NcA";
        for hash in [bcrypt.replace("$2b$", "$2y$"), bcrypt.replace("$2b$", "$2a$"), argon.into()] {
            assert!(is_known(&hash));
            assert!(is_right("boat".into(), Some(hash.clone())).await.unwrap(), "{hash}");
            assert!(!is_right("Boat".into(), Some(hash)).await.unwrap());
        }
        assert!(!is_known("5baa61e4c9b93f3f0682250b6cf8331b7ee68fd8"));
    }

    #[test]
    fn length_is_counted_in_letters_of_any_language() {
        assert!(problem("كلمةالمرور").is_none());
        assert!(problem("كلمةالمرو").is_some());
        assert!(problem(&"x".repeat(201)).is_some());
    }
}
