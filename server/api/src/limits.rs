//! Slows down whoever tries many passwords. Only in memory: a restart forgives everybody.

use std::hash::{BuildHasher, RandomState};
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use axkit::prelude::*;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use uuid::Uuid;

#[derive(Clone)]
pub struct Limits(Arc<Inner>);

struct Inner {
    hasher: RandomState,
    /// One account from one address: 10 tries, then one every 30 seconds.
    together: DefaultKeyedRateLimiter<u64>,
    /// One address, maybe a whole office behind it: 100 tries, then one every second.
    address: DefaultKeyedRateLimiter<u64>,
    /// One account from anywhere: 100 tries, then one every 10 seconds. Higher than the first, so a
    /// stranger cannot easily lock somebody out.
    anywhere: DefaultKeyedRateLimiter<u64>,
    /// The 6-digit code of one person: 10 tries, then one every 5 minutes. Only whoever knows the
    /// password gets here, so this can be strict.
    codes: DefaultKeyedRateLimiter<u64>,
}

impl Default for Limits {
    fn default() -> Self {
        Self(Arc::new(Inner {
            hasher: RandomState::new(),
            together: limiter(10, 30),
            address: limiter(100, 1),
            anywhere: limiter(100, 10),
            codes: limiter(10, 300),
        }))
    }
}

fn limiter(tries: u32, then_every_seconds: u64) -> DefaultKeyedRateLimiter<u64> {
    let tries = NonZeroU32::new(tries).unwrap_or(NonZeroU32::MIN);
    let quota = Quota::with_period(Duration::from_secs(then_every_seconds));
    RateLimiter::keyed(quota.unwrap_or(Quota::per_second(tries)).allow_burst(tries))
}

impl Limits {
    /// Ask before every try. `what` is what they try to open, such as "login sam@example.com". It
    /// may be something that does not exist.
    pub fn one_more_try(&self, ip: IpAddr, what: Option<&str>) -> ApiResult<()> {
        let Inner { hasher, together, address, anywhere, codes: _ } = &*self.0;
        if together.len() + anywhere.len() > 100_000 {
            self.tidy(); // somebody uses many addresses, so do not wait for the next hour
        }
        let ip = network(ip);
        // Fingerprints instead of the texts, so long texts do not fill the memory.
        let allowed = address.check_key(&hasher.hash_one(ip)).is_ok()
            && what.is_none_or(|what| {
                together.check_key(&hasher.hash_one((ip, what))).is_ok()
                    && anywhere.check_key(&hasher.hash_one(what)).is_ok()
            });
        allowed.then_some(()).ok_or_else(too_many)
    }

    /// Ask before every 6-digit code.
    pub fn one_more_code(&self, person: Uuid) -> ApiResult<()> {
        let person = self.0.hasher.hash_one(person);
        self.0.codes.check_key(&person).map_err(|_| too_many())
    }

    /// Forgets everybody who has all tries back.
    pub fn tidy(&self) {
        for limiter in [&self.0.together, &self.0.address, &self.0.anywhere, &self.0.codes] {
            limiter.retain_recent();
            limiter.shrink_to_fit();
        }
    }
}

fn too_many() -> ApiError {
    ApiError::new(StatusCode::TOO_MANY_REQUESTS, "Too many tries. Please wait a few minutes.")
}

/// With IPv6 everybody has a whole network of addresses, so the network counts as one.
fn network(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => IpAddr::V6((v6.to_bits() >> 64 << 64).into()),
    }
}
