//! The 6-digit codes that an app on the phone shows, a new one every half minute (TOTP).

use totp_rs::{Builder, Secret, Totp};

/// For the app: the secret to type, and the same as a link for a QR code.
pub struct New {
    pub secret: String,
    pub url: String,
}

fn totp(secret: &str, account: &str) -> Option<Totp> {
    let account = account.replace(':', " "); // has a meaning in the link
    let totp = Builder::new().with_secret(Secret::try_from_base32(secret).ok()?);
    totp.with_issuer(Some("Raff")).with_account_name(account).build().ok()
}

pub fn new(account: &str) -> Option<New> {
    let secret = Secret::generate().to_base32();
    Some(New { url: totp(&secret, account)?.to_url().ok()?, secret })
}

/// Which half minute this code belongs to. The one before and the one after count too, because
/// clocks differ. Nothing if it is wrong, or if this is not one of our secrets (32 letters).
pub fn check(secret: &str, code: &str, unix_time: i64) -> Option<i64> {
    let secret = Some(secret).filter(|secret| secret.len() == 32)?;
    let step = totp(secret, "")?.check(code, unix_time.try_into().ok()?)?;
    step.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::{check, new};

    #[test]
    fn codes_count_for_a_minute_and_a_half() {
        // From the standard, RFC 6238.
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"; // gitleaks:allow
        assert_eq!(check(secret, "287082", 59), Some(1));
        assert_eq!(check(secret, "287082", 89), Some(1), "one step late");
        assert_eq!(check(secret, "287082", 90), None, "too late");
        assert_eq!(check(secret, "287083", 59), None);
        for strange in ["", "28708", "2870820", "٢٨٧٠٨٢", "28708\0"] {
            assert_eq!(check(secret, strange, 59), None);
        }
        assert_eq!(check("too short", "287082", 59), None);
        assert_eq!(check(&"GEZDGNBV".repeat(100), "287082", 59), None, "too long");
        assert_eq!(check(secret, "287082", -1), None);
    }

    #[test]
    fn the_app_gets_a_link() {
        let new = new("a:b@example.com").unwrap();
        assert!(new.url.starts_with("otpauth://totp/Raff:a%20b%40example.com?"), "{}", new.url);
        assert!(new.url.contains(&new.secret));
    }
}
