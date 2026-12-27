//! Films and songs that a browser cannot play as they are: they are turned into something else while
//! somebody watches. Nothing of that is kept, and jumping to another moment is a new question.

use std::sync::Arc;
use std::thread::available_parallelism;
use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::{HeaderName, header};
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use raff_core::disk::Disk;
use raff_core::helper::PATIENCE;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::select;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::timeout;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::downloads::{Which, attachment};
use crate::files::{gone, need};
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::trash::KeepDays;

const PIECE: usize = 128 * 1024;
/// Enough for a film in 4K. Most need a quarter of it.
const MEMORY: u32 = 1200;
/// So long somebody waits for their turn.
const TURN: Duration = Duration::from_secs(30);
/// Whoever takes nothing for so long is not watching any more.
const PAUSE: Duration = Duration::from_mins(2);

/// Who has to wait. Together they never take everything the machine has.
#[derive(Clone)]
pub struct Films {
    /// Even one that is only passed on needs some memory.
    all: Arc<Semaphore>,
    /// Each of these takes up to four processors, but most are much faster than the film.
    converted: Arc<Semaphore>,
}

impl Default for Films {
    fn default() -> Self {
        let processors = available_parallelism().map_or(1, Into::into);
        let places = |most| Arc::new(Semaphore::new(most));
        Self { all: places((processors * 4).max(16)), converted: places((processors / 4).max(2)) }
    }
}

#[derive(Clone)]
pub struct Player {
    pub disk: Disk,
    pub looking: Looking,
    pub films: Films,
}

async fn turn(places: &Arc<Semaphore>) -> ApiResult<OwnedSemaphorePermit> {
    let place = timeout(TURN, Arc::clone(places).acquire_owned()).await;
    let many = "Many people watch films right now. Try again in a few minutes, or download it.";
    place
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, many))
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
    player.play(&file.name, &content, &moment).await
}

impl Player {
    pub async fn play(&self, name: &str, stored: &Stored, moment: &Moment) -> ApiResult<Response> {
        let from = moment.from;
        if !(0.0..1e7).contains(&from) {
            return Err(ApiError::bad_request("No film has such a moment."));
        }
        let helper = self.looking.helper().ok_or_else(|| {
            ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "raff-helper is not installed.")
        })?;
        let in_all = turn(&self.films.all).await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let mut film = helper.film(file.try_clone()?, MEMORY).await?.ok_or_else(cannot)?;
        film.is_copied &= !moment.convert;
        let converted = match film.is_copied {
            true => None,
            false => Some(turn(&self.films.converted).await?),
        };
        let mut playing = helper.play(file, MEMORY, from, &film)?;
        let mut out = BufReader::with_capacity(PIECE, playing.stdout.take().ok_or_else(cannot)?);
        let begins = timeout(PATIENCE, out.fill_buf()).await;
        if begins.map_err(|_| cannot())??.is_empty() {
            return Err(cannot());
        }
        // It ends when nobody listens, and everything it needed goes with it.
        let (body, pieces) = mpsc::channel(1);
        tokio::spawn(async move {
            let _until_the_end = (playing, in_all, converted);
            let mut out = ReaderStream::with_capacity(out, PIECE);
            while let Some(piece) = select! {
                piece = out.next() => piece,
                () = body.closed() => None,
            } {
                if !matches!(timeout(PAUSE, body.send(piece)).await, Ok(Ok(()))) {
                    return;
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
