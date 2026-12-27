//! Films and songs that a browser cannot play as they are: they are turned into something else while
//! somebody watches. Nothing of that is kept, and jumping to another moment is a new question.

use std::fs;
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
use tokio::sync::mpsc::error::TrySendError;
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

/// Who has to wait.
#[derive(Clone)]
pub struct Films {
    /// In megabytes. All films together never take everything there is.
    memory: Arc<Semaphore>,
    most: u32,
    /// Each one that is converted right now takes up to four processors. This is much faster than the
    /// film, so everybody needs it only now and then.
    processors: Arc<Semaphore>,
}

impl Default for Films {
    fn default() -> Self {
        let processors = available_parallelism().map_or(1, Into::into);
        let most = room(
            &fs::read_to_string("/sys/fs/cgroup/memory.max").unwrap_or_default(),
            &fs::read_to_string("/proc/meminfo").unwrap_or_default(),
        );
        Self {
            memory: Arc::new(Semaphore::new(most as usize)),
            most,
            processors: Arc::new(Semaphore::new((processors / 4).max(2))),
        }
    }
}

/// So many megabytes films may use: all that this container has, without what Raff needs for
/// everything else. Outside of a container, half of the machine.
fn room(limit: &str, machine: &str) -> u32 {
    let limit = limit.trim().parse::<u64>().map(|bytes| bytes >> 20);
    let all = machine.split_whitespace().nth(1).and_then(|it| it.parse::<u64>().ok());
    let half = all.map_or(1024, |kilobytes| kilobytes >> 11);
    let room = limit.map_or(half, |limit| limit.saturating_sub(512).min(half * 2));
    u32::try_from(room).unwrap_or(u32::MAX).max(300) // enough for one that is not in 4K
}

#[derive(Clone)]
pub struct Player {
    pub disk: Disk,
    pub looking: Looking,
    pub films: Films,
}

async fn turn(places: &Arc<Semaphore>, many: u32) -> ApiResult<OwnedSemaphorePermit> {
    let place = timeout(TURN, Arc::clone(places).acquire_many_owned(many)).await;
    let text = "Many people watch films right now. Try again in a few minutes, or download it.";
    place
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, text))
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
        let Films { memory, most, processors } = &self.films;
        let looks = turn(memory, 100).await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let mut film = helper.film(file.try_clone()?, MEMORY).await?.ok_or_else(cannot)?;
        film.is_copied &= !moment.convert;
        drop(looks); // whoever has a place never waits for another one
        let place = turn(memory, film.megabytes.min(*most)).await?;
        let is_converted = !film.is_copied;
        let mut works = if is_converted { Some(turn(processors, 1).await?) } else { None };
        let mut playing = helper.play(file, MEMORY, from, &film)?;
        let mut out = BufReader::with_capacity(PIECE, playing.stdout.take().ok_or_else(cannot)?);
        let begins = timeout(PATIENCE, out.fill_buf()).await;
        if begins.map_err(|_| cannot())??.is_empty() {
            return Err(cannot());
        }
        let (body, pieces) = mpsc::channel(1);
        let processors = Arc::clone(processors);
        let send = async move |body: &mpsc::Sender<_>| {
            let mut out = ReaderStream::with_capacity(out, PIECE);
            while let Some(piece) = out.next().await {
                let Err(TrySendError::Full(piece)) = body.try_send(piece) else { continue };
                // They have enough for now, so somebody else can go on.
                drop(works.take());
                if !matches!(timeout(PAUSE, body.send(piece)).await, Ok(Ok(()))) {
                    return;
                }
                if is_converted {
                    works = Arc::clone(&processors).acquire_owned().await.ok();
                }
            }
        };
        // It ends when nobody listens, and everything it needed goes with it.
        tokio::spawn(async move {
            let _until_the_end = (playing, place);
            select! { () = send(&body) => {}, () = body.closed() => {} }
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

#[cfg(test)]
mod tests {
    use super::room;

    #[test]
    fn films_leave_room_for_everything_else() {
        let machine = "MemTotal:        8000000 kB\nMemFree:         1000000 kB";
        assert_eq!(room("2147483648\n", machine), 1536);
        assert_eq!(room("536870912\n", machine), 300);
        for no_limit in ["max\n", ""] {
            assert_eq!(room(no_limit, machine), 3906);
        }
        assert_eq!(room("99999999999999", machine), 7812, "more than there is");
        assert_eq!(room("", ""), 1024);
    }
}
