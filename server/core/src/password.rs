//! Passwords. Checking one is slow on purpose, so somebody who steals the database cannot try many.

use std::{sync::LazyLock, time::Duration};

use tokio::{sync::Semaphore, task::spawn_blocking, time::timeout};

/// Each check needs about 20 MB of memory, so many logins at once wait in line.
static AT_ONCE: Semaphore = Semaphore::const_new(4);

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
        password_auth::verify_password(password, hash).is_ok() && known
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

    #[test]
    fn length_is_counted_in_letters_of_any_language() {
        assert!(problem("كلمةالمرور").is_none());
        assert!(problem("كلمةالمرو").is_some());
        assert!(problem(&"x".repeat(201)).is_some());
    }
}
