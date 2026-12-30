//! Messages on a device that does not have Raff open. They go through the push service of its
//! browser or phone, which cannot read them: only the device has the key.

use std::error::Error;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axkit::axum::http::HeaderValue;
use axkit::prelude::*;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use futures_util::{StreamExt, stream};
use raff_core::vault::Vault;
use raff_db::news::{News, NewsKind};
use raff_db::pushes::{self, Place, ToPush};
use raff_db::{Db, settings};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect;
use serde::{Deserialize, Serialize};
use tokio::time::{Instant, sleep, timeout_at};
use web_push_native::jwt_simple::algorithms::ES256KeyPair;
use web_push_native::jwt_simple::prelude::ECDSAP256PublicKeyLike;
use web_push_native::{Auth, WebPushBuilder, p256::PublicKey};

use crate::cleaning;
use crate::device::LoggedIn;

const NAME: &str = "push";
const PAUSE: Duration = Duration::from_secs(5);
const WAIT: Duration = Duration::from_secs(5);
/// A phone that is off gets it if it comes back within a day.
const DAY: HeaderValue = HeaderValue::from_static("86400");
/// The signature is only for now. Some push services refuse one that is good for a whole day.
const SIGNED: Duration = Duration::from_hours(12);
const AT_ONCE: usize = 50;
/// Push services want to know whom they can ask about a message. Which Raff it is, is not their
/// business.
const CONTACT: &str = "https://push.raffdrive.app";
/// All messages are this long, or twice if there is a very long name. Otherwise their length would
/// say something about what is in them.
const LENGTH: usize = 1024;

/// The variables that start with `RAFF__PUSH__`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Push services in the own network are fine too. Everybody can then make Raff knock at any
    /// door there, so it is off.
    pub local: bool,
}

#[derive(Clone)]
pub struct Push {
    vault: Vault,
    rules: Rules,
    http: reqwest::Client,
}

impl Rules {
    /// Whether Raff may send something to this address.
    fn take(self, endpoint: &str) -> bool {
        let Ok(url) = reqwest::Url::parse(endpoint) else { return false };
        let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
        endpoint.len() <= 2000
            && !host.is_empty()
            && match url.scheme() {
                "https" => self.local || host.parse().map_or(true, is_outside),
                "http" => self.local,
                _ => false,
            }
    }
}

impl Push {
    pub fn new(vault: Vault, rules: Rules) -> reqwest::Result<Self> {
        let mut http = reqwest::Client::builder().timeout(WAIT).redirect(redirect::Policy::none());
        if !rules.local {
            http = http.dns_resolver(Arc::new(Outside)).https_only(true);
        }
        Ok(Self { vault, rules, http: http.build()? })
    }

    /// With this key Raff signs what it sends. The first time, it makes one.
    async fn key(&self, db: &Db) -> cleaning::Result<ES256KeyPair> {
        if let Some(key) = self.saved_key(db).await? {
            return Ok(key);
        }
        let new = ES256KeyPair::generate();
        let locked = self.vault.lock(NAME, &BASE64_URL_SAFE_NO_PAD.encode(new.to_bytes()));
        let locked = locked.ok_or("cannot lock the key for messages")?;
        let value = BASE64_URL_SAFE_NO_PAD.encode(locked);
        if settings::set_once(db, NAME, &value).await? {
            return Ok(new);
        }
        if let Some(key) = self.saved_key(db).await? {
            return Ok(key); // somebody else was faster
        }
        // It was locked with a key that is gone. Every device notices it and signs up again.
        settings::set(db, NAME, &value).await?;
        Ok(new)
    }

    async fn saved_key(&self, db: &Db) -> cleaning::Result<Option<ES256KeyPair>> {
        let locked = settings::get::<String>(db, NAME).await?;
        let locked = locked.and_then(|it| BASE64_URL_SAFE_NO_PAD.decode(it).ok());
        let key = locked.and_then(|it| self.vault.unlock(NAME, &it));
        let key = key.and_then(|it| BASE64_URL_SAFE_NO_PAD.decode(it).ok());
        Ok(key.and_then(|it| ES256KeyPair::from_bytes(&it).ok()))
    }

    pub async fn run(self, db: Db) {
        loop {
            if let Err(error) = self.all(&db).await {
                tracing::error!(%error, "cannot send the news to devices, trying again");
                sleep(WAIT).await;
            }
            sleep(PAUSE).await;
        }
    }

    /// Sends everything that waits.
    pub async fn all(&self, db: &Db) -> cleaning::Result<()> {
        let waiting = pushes::waiting(db).await?;
        if waiting.is_empty() {
            return Ok(());
        }
        let key = self.key(db).await?;
        let devices = waiting.chunk_by(|a, b| a.session == b.session);
        let sends: Vec<_> = devices.map(|news| self.to_device(db, &key, news)).collect();
        let mut all = stream::iter(sends).buffer_unordered(AT_ONCE);
        let mut result = Ok(());
        while let Some(done) = all.next().await {
            result = result.and(done); // the others still have to finish
        }
        result
    }

    async fn to_device(
        &self,
        db: &Db,
        key: &ES256KeyPair,
        news: &[ToPush],
    ) -> cleaning::Result<()> {
        // Everybody chooses the place for their own messages. A slow one must not hold up the others.
        let until = Instant::now() + WAIT;
        // One message about all that belongs together.
        for some in news.chunk_by(belong_together) {
            let Some(last) = some.last() else { continue };
            let sent = timeout_at(until, self.send(key, some)).await;
            match sent.unwrap_or_else(|_| Sent::Later("it is too slow".into())) {
                Sent::Yes => pushes::sent(db, last.session, last.id).await?,
                Sent::Gone => return Ok(pushes::gone(db, last.session, &last.endpoint).await?),
                Sent::Later(why) => {
                    tracing::warn!(why, "a push service does not take a message");
                    return Ok(pushes::pause(db, last.session).await?);
                }
            }
        }
        Ok(())
    }

    async fn send(&self, key: &ES256KeyPair, news: &[ToPush]) -> Sent {
        let Some(first) = news.first() else { return Sent::Yes };
        let Some(request) = request(key, first, news.len() - 1) else {
            return Sent::Gone; // the place is broken, nothing will ever arrive there
        };
        if !self.rules.take(&first.endpoint) {
            return Sent::Gone;
        }
        let Ok(request) = request.try_into() else { return Sent::Gone };
        match self.http.execute(request).await {
            Ok(answer) if answer.status().is_success() => Sent::Yes,
            Ok(answer) => match answer.status().as_u16() {
                404 | 410 => Sent::Gone, // the device does not want it any more
                // It never takes this one, so the next ones do not wait for it.
                status @ (400 | 413) => {
                    tracing::warn!(status, "a push service refuses a message");
                    Sent::Yes
                }
                status => Sent::Later(status.to_string()),
            },
            Err(error) => Sent::Later(error.without_url().to_string()),
        }
    }
}

enum Sent {
    Yes,
    Gone,
    Later(String),
}

fn belong_together(a: &ToPush, b: &ToPush) -> bool {
    (a.kind, &a.by) == (b.kind, &b.by) && a.kind != NewsKind::NewDevice
}

/// What a device gets: the first of the news as in the list, and how many more of the same kind there
/// are. The device makes the words, in its own language.
#[derive(Serialize)]
struct Message {
    #[serde(flatten)]
    news: News,
    others: usize,
}

type Request = axkit::axum::http::Request<Vec<u8>>;

fn request(key: &ES256KeyPair, news: &ToPush, others: usize) -> Option<Request> {
    let news_itself = News {
        id: news.id,
        kind: news.kind,
        at: news.at,
        by: news.by.clone(),
        item: news.item,
        folder: None, // a message about a virus leads to the list
        is_folder: news.is_folder,
        name: news.name.clone(),
        ip: news.ip.clone(),
        count: news.count,
        is_seen: false,
    };
    let message = Message { news: news_itself, others };
    let to = PublicKey::from_sec1_bytes(&news.key).ok()?;
    let auth = Auth::try_from(&*news.auth).ok()?;
    let builder = WebPushBuilder::new(news.endpoint.parse().ok()?, to, auth)
        .with_valid_duration(SIGNED)
        .with_vapid(key, CONTACT);
    let mut request = builder.build(filled(serde_json::to_vec(&message).ok()?)).ok()?;
    request.headers_mut().insert("ttl", DAY);
    // Phones that sleep wake up for it. Without this it can take hours.
    request.headers_mut().insert("urgency", HeaderValue::from_static("high"));
    Some(request)
}

fn filled(mut json: Vec<u8>) -> Vec<u8> {
    let length = if json.len() <= LENGTH { LENGTH } else { json.len().max(2 * LENGTH) };
    json.resize(length, b' '); // spaces after JSON mean nothing
    json
}

/// Finds only computers on the internet. Otherwise somebody could make Raff knock at doors inside
/// the network where it runs.
struct Outside;

impl Resolve for Outside {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let all = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let outside: Vec<SocketAddr> = all.filter(|it| is_outside(it.ip())).collect();
            if outside.is_empty() {
                return Err(Box::<dyn Error + Send + Sync>::from("it is not on the internet"));
            }
            Ok(Box::new(outside.into_iter()) as Addrs)
        })
    }
}

fn is_outside(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            let is_shared = a == 100 && (64..128).contains(&b); // of providers, and Tailscale
            !(a == 0 || a >= 224 || is_shared)
                && !(ip.is_loopback() || ip.is_private() || ip.is_link_local())
        }
        // Only these are given out.
        IpAddr::V6(ip) => ip.octets().first().is_some_and(|first| first >> 5 == 0b001),
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MyPush {
    /// The key of this Raff. A device signs up with it, and then takes messages only from here.
    key: String,
    /// Where this device gets its messages. Nothing if it gets none.
    endpoint: Option<String>,
}

/// Whether this device gets messages while Raff is not open.
#[get("/api/news/push")]
async fn my_push(
    State(db): State<Db>,
    State(push): State<Push>,
    me: LoggedIn,
) -> ApiResult<Json<MyPush>> {
    let key = push.key(&db).await.map_err(ApiError::internal)?;
    let key = key.public_key().public_key().to_bytes_uncompressed();
    let endpoint = pushes::endpoint(&db, me.session.id).await?;
    Ok(Json(MyPush { key: BASE64_URL_SAFE_NO_PAD.encode(key), endpoint }))
}

/// What the push service of a browser or phone gave to this device.
#[derive(Deserialize, ToSchema)]
struct NewPush {
    endpoint: String,
    /// Called `p256dh` in browsers.
    key: String,
    auth: String,
}

/// From now on this device gets messages.
#[put("/api/news/push")]
async fn push_here(
    State(db): State<Db>,
    State(push): State<Push>,
    me: LoggedIn,
    Json(NewPush { endpoint, key, auth }): Json<NewPush>,
) -> ApiResult<StatusCode> {
    let wrong = || ApiError::bad_request("Raff cannot send messages to this place.");
    if !push.rules.take(&endpoint) {
        return Err(wrong());
    }
    // Some phones add a "=" at the end.
    let decode = |text: &str| BASE64_URL_SAFE_NO_PAD.decode(text.trim_end_matches('='));
    let key = decode(&key).map_err(|_| wrong())?;
    let auth = decode(&auth).map_err(|_| wrong())?;
    PublicKey::from_sec1_bytes(&key).map_err(|_| wrong())?;
    Auth::try_from(&*auth).map_err(|_| wrong())?;
    let mut tx = db.begin().await?;
    if !pushes::set(&mut tx, me.session.id, &Place { endpoint, key, auth }).await? {
        return Err(wrong());
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// From now on this device gets none.
#[delete("/api/news/push")]
async fn no_push(State(db): State<Db>, me: LoggedIn) -> ApiResult<StatusCode> {
    pushes::remove(&db, me.session.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::{Rules, filled, is_outside};

    #[test]
    fn the_length_says_nothing() {
        for (before, after) in [(2, 1024), (1024, 1024), (1025, 2048), (2048, 2048), (3000, 3000)] {
            assert_eq!(filled(vec![b'x'; before]).len(), after);
        }
    }

    #[test]
    fn sends_only_to_the_internet() {
        let (usual, local) = (Rules::default(), Rules { local: true });
        for (address, is_usual, is_local) in [
            ("https://push.example.com/abc", true, true),
            ("http://push.example.com/abc", false, true),
            ("https://192.168.1.2/abc", false, true),
            ("https://[::1]:8080/abc", false, true),
            ("https://2130706433/", false, true), // 127.0.0.1 in disguise
            ("file:///etc/passwd", false, false),
            ("nothing", false, false),
        ] {
            assert_eq!(
                (usual.take(address), local.take(address)),
                (is_usual, is_local),
                "{address}"
            );
        }
    }

    #[test]
    fn only_the_internet_is_outside() {
        for inside in [
            "127.0.0.1",
            "10.1.2.3",
            "172.20.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.1.1",
            "0.0.0.0",
            "255.255.255.255",
            "::1",
            "::",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "ff02::1",
            "64:ff9b::a00:1",
        ] {
            assert!(!is_outside(inside.parse().unwrap()), "{inside}");
        }
        for outside in ["1.1.1.1", "100.128.0.1", "172.32.0.1", "2606:4700::1111"] {
            assert!(is_outside(outside.parse().unwrap()), "{outside}");
        }
    }
}
