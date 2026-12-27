//! Slows down whoever tries many passwords. Only in memory: a restart forgives everybody.

use std::hash::{BuildHasher, RandomState};
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use axkit::prelude::*;
use governor::{DefaultDirectRateLimiter, DefaultKeyedRateLimiter, Quota, RateLimiter};
use uuid::Uuid;

#[derive(Clone)]
pub struct Limits(Arc<Inner>);

struct Inner {
    hasher: RandomState,
    /// One account from one address: 10 tries, then one every 30 seconds.
    together: DefaultKeyedRateLimiter<u64>,
    /// One address, maybe a whole office behind it: 100 tries, then one every second.
    address: DefaultKeyedRateLimiter<u64>,
    /// The same without anything to guess, such as opening an invitation: 1000, then 10 every
    /// second. A whole company may do that on the same morning.
    visits: DefaultKeyedRateLimiter<u64>,
    /// One account from anywhere: 100 tries, then one every 10 seconds. Higher than the first, so a
    /// stranger cannot easily lock somebody out.
    anywhere: DefaultKeyedRateLimiter<u64>,
    /// The authenticator code of one person: 10 tries, then one every 5 minutes. Only whoever knows the
    /// password gets here, so this can be strict.
    codes: DefaultKeyedRateLimiter<u64>,
    /// Broken pages of everybody together: 20, then one every minute. More say nothing new.
    reports: DefaultDirectRateLimiter,
}

impl Default for Limits {
    fn default() -> Self {
        Self(Arc::new(Inner {
            hasher: RandomState::new(),
            together: limiter(10, Duration::from_secs(30)),
            address: limiter(100, Duration::from_secs(1)),
            visits: limiter(1000, Duration::from_millis(100)),
            anywhere: limiter(100, Duration::from_secs(10)),
            codes: limiter(10, Duration::from_mins(5)),
            reports: RateLimiter::direct(quota(20, Duration::from_mins(1))),
        }))
    }
}

fn limiter(tries: u32, then_every: Duration) -> DefaultKeyedRateLimiter<u64> {
    RateLimiter::keyed(quota(tries, then_every))
}

fn quota(tries: u32, then_every: Duration) -> Quota {
    let tries = NonZeroU32::new(tries).unwrap_or(NonZeroU32::MIN);
    Quota::with_period(then_every).unwrap_or(Quota::per_second(tries)).allow_burst(tries)
}

impl Limits {
    /// Ask before every try. `what` is what they try to open, such as "login sam@example.com". It
    /// may be something that does not exist.
    pub fn one_more_try(&self, ip: IpAddr, what: &str) -> ApiResult<()> {
        let Inner { hasher, together, address, anywhere, .. } = &*self.0;
        let ip = network(ip);
        // Fingerprints instead of the texts, so long texts do not fill the memory.
        let allowed = address.check_key(&hasher.hash_one(ip)).is_ok()
            && together.check_key(&hasher.hash_one((ip, what))).is_ok()
            && anywhere.check_key(&hasher.hash_one(what)).is_ok();
        allowed.then_some(()).ok_or_else(too_many)
    }

    /// Ask before everything else that a stranger can do and that costs us something.
    pub fn one_more_visit(&self, ip: IpAddr) -> ApiResult<()> {
        let ip = self.0.hasher.hash_one(network(ip));
        self.0.visits.check_key(&ip).map_err(|_| too_many())
    }

    /// Ask before every authenticator code.
    pub fn one_more_code(&self, person: Uuid) -> ApiResult<()> {
        let person = self.0.hasher.hash_one(person);
        self.0.codes.check_key(&person).map_err(|_| too_many())
    }

    /// Ask before a stranger can write into the log.
    pub fn one_more_report(&self) -> ApiResult<()> {
        self.0.reports.check().map_err(|_| too_many())
    }

    /// Forgets everybody who has all tries back.
    pub fn tidy(&self) {
        let Inner { together, address, visits, anywhere, codes, .. } = &*self.0;
        for limiter in [together, address, visits, anywhere, codes] {
            limiter.retain_recent();
            limiter.shrink_to_fit();
        }
    }
}

fn too_many() -> ApiError {
    ApiError::new(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Please wait a few minutes.")
}

/// With IPv6 one connection often has 256 networks, and a free tunnel 65536. They count as one.
pub fn network(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => IpAddr::V6((v6.to_bits() >> 80 << 80).into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_company_comes_on_its_first_day() {
        let (limits, office) = (Limits::default(), [203, 0, 113, 7].into());
        let let_in = (0..1100).filter(|_| limits.one_more_visit(office).is_ok()).count();
        assert!((1000..1010).contains(&let_in), "{let_in}");
        assert!(limits.one_more_visit([203, 0, 113, 8].into()).is_ok(), "somebody else");
        assert!(limits.one_more_try(office, "login sam").is_ok(), "a password is another matter");
    }
}
