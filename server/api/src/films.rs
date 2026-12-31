//! Films and songs that a browser cannot play as they are: they are turned into something else while
//! somebody watches. Nothing of that is kept, and jumping to another moment is a new question.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::{HeaderName, header};
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use futures_util::{StreamExt, stream};
use raff_core::disk::Disk;
use raff_core::helper::Film;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::select;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio::time::{Instant, timeout};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::downloads::{Which, attachment};
use crate::files::{gone, need};
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::{Somebody, Turns, Work};

const PIECE: usize = 128 * 1024;
/// Enough for a film in 4K. Most need a quarter of it.
const MEMORY: u32 = 1200;
/// To see what is in it.
const LOOK: u32 = 100;
/// If nothing comes for so long, nothing will come any more.
const NOTHING: Duration = Duration::from_secs(30);
/// Whoever takes nothing for so long is not watching any more.
const PAUSE: Duration = Duration::from_mins(2);
/// After so much work, others come first.
const SHARE: Duration = Duration::from_secs(4);
/// So many films it knows by heart, at most.
const KNOWN: usize = 1000;

#[derive(Clone)]
pub struct Player {
    pub disk: Disk,
    pub looking: Looking,
    pub turns: Turns,
    /// What is in the films that somebody watched, by the ID of their content. So nobody waits for that
    /// again who jumps to another moment.
    pub known: Arc<Mutex<HashMap<i64, Film>>>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Moment {
    /// The second where it begins.
    #[serde(default)]
    from: f64,
    /// Convert everything, also what most browsers know. For one that had trouble with it.
    #[serde(default)]
    convert: bool,
}

/// Plays a film or a song in a form that every browser knows, from any moment on: H.264 and AAC in
/// small pieces of MP4. For what a browser cannot play as it is. `Content-Type` says what is in it, and
/// `Raff-Seconds` how long the whole film is. All times in it are one second later than in the film.
#[get(
    "/api/files/{id}/film",
    timeout = none,
    params(("id" = Uuid, Path), Which, Moment),
    responses(
        (status = 200, content_type = "video/mp4", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn play_film(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(which): Query<Which>,
    Query(moment): Query<Moment>,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let file = need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, me.session.person, id, which.version, days).await?;
    let content = content.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.play((me.session.person, None), &file.name, &content, &moment).await
}

impl Player {
    pub async fn play(
        &self,
        who: Somebody,
        name: &str,
        stored: &Stored,
        moment: &Moment,
    ) -> ApiResult<Response> {
        let from = moment.from;
        if !(0.0..1e7).contains(&from) {
            return Err(ApiError::bad_request("No film has such a moment."));
        }
        let helper = self.looking.helper().ok_or_else(|| {
            ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "raff-helper is not installed.")
        })?;
        let one = self.turns.one_more(who).await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let known = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = known().get(&stored.id).cloned();
        let mut film = if let Some(film) = seen {
            film
        } else {
            // It gives this back before it asks for more. Otherwise two could wait for each other.
            let _memory = self.turns.memory(LOOK).await?;
            let film = helper.film(file.try_clone()?, LOOK).await?.ok_or_else(cannot)?;
            let mut known = known();
            if known.len() >= KNOWN {
                known.clear();
            }
            known.insert(stored.id, film.clone());
            film
        };
        film.is_copied &= !moment.convert;
        let needs = film.needs();
        let memory = self.turns.memory(needs).await?;
        let is_converted = !film.is_copied;
        let mut works =
            if is_converted { Some(self.turns.processor(Work::Now).await?) } else { None };
        // Programs ask for more than they use. An evil film still cannot take everything.
        let limit = needs.saturating_mul(3) / 2;
        let mut playing = helper.play(file, limit.min(MEMORY), from, &film)?;
        let mut out = BufReader::with_capacity(PIECE, playing.out().ok_or_else(cannot)?);
        // On a slow disk, the way to a late moment can be long.
        let begins = timeout(NOTHING * 2, out.fill_buf()).await;
        if begins.map_err(|_| cannot())??.is_empty() {
            return Err(cannot());
        }
        let (body, pieces) = mpsc::channel(1);
        let on_disk = stored.path.clone();
        let turns = self.turns.clone();
        // Whether somebody still listens when nothing more comes.
        let send = async move |body: &mpsc::Sender<_>| {
            let mut out = ReaderStream::with_capacity(out, PIECE);
            let mut began = Instant::now();
            while let Ok(Some(piece)) = timeout(NOTHING, out.next()).await {
                let left = body.try_send(piece).err();
                if left.is_none() && (!is_converted || began.elapsed() < SHARE) {
                    continue;
                }
                // They have enough for now, or they had their share. Somebody else can go on.
                drop(works.take());
                if let Some(TrySendError::Full(piece) | TrySendError::Closed(piece)) = left
                    && !matches!(timeout(PAUSE, body.send(piece)).await, Ok(Ok(())))
                {
                    return false;
                }
                while is_converted && works.is_none() {
                    works = turns.processor(Work::Now).await.ok();
                }
                began = Instant::now();
            }
            true
        };
        // It ends when nobody listens, and everything it needed goes with it.
        tokio::spawn(async move {
            let _until_the_end = (memory, one);
            let is_over = select! { is_over = send(&body) => is_over, () = body.closed() => false };
            // Players see that it is too short, and ask for the rest. Nobody else would notice.
            if is_over {
                match timeout(Duration::from_secs(1), playing.wait()).await {
                    Ok(Ok(status)) if status.success() => {}
                    Ok(Ok(status)) => tracing::warn!(%status, on_disk, "a film broke off"),
                    _ => tracing::warn!(on_disk, "a film got stuck"),
                }
            }
        });
        let pieces =
            stream::unfold(pieces, async |mut pieces| Some((pieces.recv().await?, pieces)));
        let codecs = [(film.has_picture, "avc1.640028"), (film.has_sound, "mp4a.40.2")];
        let codecs: Vec<_> = codecs.iter().filter(|(has, _)| *has).map(|(_, name)| *name).collect();
        let more = [
            (header::CONTENT_TYPE, format!("video/mp4; codecs=\"{}\"", codecs.join(", "))),
            (header::CACHE_CONTROL, "no-store".to_owned()),
            (HeaderName::from_static("raff-seconds"), film.seconds.unwrap_or(0.0).to_string()),
            // Otherwise nginx would first collect a lot of it.
            (HeaderName::from_static("x-accel-buffering"), "no".to_owned()),
        ];
        Ok((attachment(name), more, Body::from_stream(pieces)).into_response())
    }
}

fn cannot() -> ApiError {
    let text = "This file is damaged, or it is of a kind that Raff cannot play.";
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, text)
}
