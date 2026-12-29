//! What is in a zip, as if it were a folder: its lines, one file of it, or some of it as another
//! zip. Nothing is unpacked for that, so it is as quick for a big one.

use std::process::ExitStatus;
use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::{HeaderMap, HeaderValue, header};
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use futures_util::stream;
use raff_core::disk::hex;
use raff_core::helper::Job;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Above, Item, Stored};
use raff_db::lists;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, serde::rfc3339};
use tokio::io::{self, AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::ChildStdout;
use tokio::select;
use tokio::sync::mpsc::{self, Sender};
use tokio::time::timeout;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::downloads::{Which, attachment, kind};
use crate::files::{gone, need};
use crate::films::Player;
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::{Somebody, Turn};

const PIECE: usize = 128 * 1024;
/// The list of a zip with half a million files still fits into this.
const MEMORY: u32 = 300;
/// Nearly all need less than this.
const USUAL: u32 = 100;
/// The longest line, or list of a folder, that it says.
const MOST: u64 = 16 * 1024 * 1024;
/// So many letters the helper can be told, with room for what else belongs to it.
const TOLD: usize = 1024 * 1024;
/// If nothing comes for so long, nothing will come any more.
const NOTHING: Duration = Duration::from_mins(1);
/// Whoever takes nothing for so long does not want it any more.
const PAUSE: Duration = Duration::from_mins(2);

/// A file or folder in a zip.
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ZipItem {
    /// For a folder it is the way to it, with a "/" at its end.
    id: String,
    name: String,
    is_folder: bool,
    /// It needs a password, so it cannot be opened here.
    is_locked: bool,
    /// Of a folder: everything in it.
    bytes: i64,
    /// Not every zip knows it.
    #[serde(with = "rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
}

/// What is in a folder of a zip.
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ZipLines {
    /// Folders first, both by name.
    items: Vec<ZipItem>,
    /// There are not more than these.
    is_whole: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ZipFolder {
    /// The zip itself, as a list shows it.
    pub zip: Item,
    /// The folders above the zip, the highest first.
    pub way: Vec<Above>,
    /// I may add something to the folder it is in, so it can be unpacked there.
    pub may_unpack: bool,
    #[serde(flatten)]
    pub lines: ZipLines,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Where {
    /// The ID of a folder in the zip. Without it: what is at the top.
    #[serde(default)]
    folder: String,
}

/// Several files and folders of one zip.
#[derive(Deserialize, ToSchema)]
pub struct SeveralInside {
    pub item: Vec<String>,
}

/// What is in a zip, or in one folder of it. Also for what is a zip under another name, such as APK,
/// JAR and CBZ.
#[get("/api/files/{id}/inside", params(("id" = Uuid, Path), Where))]
async fn look_inside(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(place): Query<Where>,
) -> ApiResult<Json<ZipFolder>> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    let file = need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, None, days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    let zip = lists::some(&db, person, &[id]).await?.pop().ok_or_else(gone)?;
    let (mut way, mut may_unpack) = (Vec::new(), false);
    if let Some(folder) = file.parent {
        way = files::way_to(&db, person, folder).await?;
        let folder = files::find(&db, person, folder).await?;
        may_unpack = folder.is_some_and(|folder| folder.level >= Level::Edit);
    }
    let lines = player.inside((person, None), &content, &place).await?;
    Ok(Json(ZipFolder { zip: zip.item, way, may_unpack, lines }))
}

/// Downloads one file out of a zip.
#[get(
    "/api/files/{id}/inside/files/{entry}/content",
    timeout = none,
    params(("id" = Uuid, Path), ("entry" = String, Path), Which),
    responses(
        (status = 200, content_type = "*/*", body = Vec<u8>),
        (status = 304, description = "Nothing changed since the last time"),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn download_inside(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(way): Path<(Uuid, String)>,
    Query(which): Query<Which>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let (person, (id, entry)) = (me.session.person, way);
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, which.version, days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.take_one((person, None), &content, &entry, &headers).await
}

/// Downloads some files and folders out of a zip, as another zip. See `/api/zip`.
#[post(
    "/api/files/{id}/inside/zip",
    timeout = none,
    params(("id" = Uuid, Path), Which),
    request_body(content = SeveralInside, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, content_type = "application/zip", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn download_some_inside(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(which): Query<Which>,
    Form(several): Form<SeveralInside>,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, which.version, days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.take_some((person, None), &content, &several.item).await
}

/// What the helper says before the bytes.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    name: String,
    bytes: u64,
    is_locked: bool,
}

/// A helper that takes something out of a zip.
pub struct Zipped {
    out: BufReader<ChildStdout>,
    job: Job,
    _until_the_end: [Turn; 2],
}

impl Player {
    pub async fn zip(&self, who: Somebody, stored: &Stored, words: &[&str]) -> ApiResult<Zipped> {
        if words.iter().any(|word| word.contains('\0')) {
            return Err(gone());
        }
        let helper = self.looking.helper().ok_or_else(|| {
            ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "raff-helper is not installed.")
        })?;
        let turns = [self.turns.one_more(who).await?, self.turns.memory(USUAL).await?];
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let mut job = helper.zip(file, MEMORY, words)?;
        let out = BufReader::with_capacity(PIECE, job.out().ok_or_else(cannot)?);
        Ok(Zipped { out, job, _until_the_end: turns })
    }

    /// What is in this folder of the zip.
    pub async fn inside(
        &self,
        who: Somebody,
        stored: &Stored,
        Where { folder }: &Where,
    ) -> ApiResult<ZipLines> {
        let lines = self.zip(who, stored, &["list", folder]).await?.line().await?;
        lines.ok_or_else(|| if folder.is_empty() { cannot() } else { gone() })
    }

    pub async fn take_one(
        &self,
        who: Somebody,
        stored: &Stored,
        entry: &str,
        headers: &HeaderMap,
    ) -> ApiResult<Response> {
        entry.parse::<usize>().map_err(|_| gone())?;
        let etag = [(header::ETAG, format!("\"{}-{entry}\"", hex(&stored.hash)))];
        let known = headers.get(header::IF_NONE_MATCH).and_then(|known| known.to_str().ok());
        if known.is_some_and(|known| known.contains(&etag[0].1)) {
            return Ok((StatusCode::NOT_MODIFIED, etag).into_response());
        }
        let mut zip = self.zip(who, stored, &["file", entry]).await?;
        let Start { name, bytes, is_locked } = zip.line().await?.ok_or_else(gone)?;
        if is_locked {
            let text = "This file is locked with a password. Download the zip to open it.";
            return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, text));
        }
        let more = (attachment(&name), [(header::CONTENT_TYPE, kind(&name))], etag);
        let mut answer = (more, zip.send()).into_response();
        answer.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(bytes));
        Ok(answer)
    }

    pub async fn take_some(
        &self,
        who: Somebody,
        stored: &Stored,
        items: &[String],
    ) -> ApiResult<Response> {
        // No program can be told more than this. They are the names of folders, or only numbers.
        if items.iter().map(|item| item.len() + 9).sum::<usize>() > TOLD {
            let text = "These are too many at once. Download the whole zip.";
            return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, text));
        }
        let words: Vec<_> = ["some"].into_iter().chain(items.iter().map(String::as_str)).collect();
        let mut zip = self.zip(who, stored, &words).await?;
        let Start { name, .. } = zip.line().await?.ok_or_else(cannot)?;
        let kind = [(header::CONTENT_TYPE, "application/zip")];
        Ok((attachment(&name), kind, zip.send()).into_response())
    }
}

impl Zipped {
    /// The next line. Nothing if there is none, or if it is not what it should be.
    pub async fn line<Line: DeserializeOwned>(&mut self) -> ApiResult<Option<Line>> {
        let mut line = Vec::new();
        let mut out = (&mut self.out).take(MOST);
        timeout(NOTHING, out.read_until(b'\n', &mut line)).await.map_err(|_| cannot())??;
        Ok(serde_json::from_slice(&line).ok())
    }

    /// The next piece of a file, after its length. Nothing at the end of it, or if the rest of it is
    /// broken: then `false` comes with it.
    pub async fn piece(&mut self, piece: &mut Vec<u8>) -> ApiResult<Option<bool>> {
        let next = async {
            match self.out.read_u32().await? {
                0 => Ok(Some(true)),
                u32::MAX => Ok(Some(false)),
                length => {
                    piece.resize(length.min(PIECE as u32) as usize, 0);
                    self.out.read_exact(piece).await?;
                    Ok::<_, io::Error>(None)
                }
            }
        };
        Ok(timeout(NOTHING, next).await.map_err(|_| cannot())??)
    }

    /// Did it say everything that it wanted to?
    pub async fn is_done(&mut self) -> bool {
        let ended = timeout(NOTHING, self.job.wait()).await;
        ended.is_ok_and(|status| status.as_ref().is_ok_and(ExitStatus::success))
    }

    /// Everything else that it says. It ends when nobody listens.
    fn send(mut self) -> Body {
        let (body, pieces) = mpsc::channel(1);
        tokio::spawn(async move {
            select! { () = self.send_to(&body) => {}, () = body.closed() => {} }
        });
        let pieces =
            stream::unfold(pieces, async |mut pieces| Some((pieces.recv().await?, pieces)));
        Body::from_stream(pieces)
    }

    async fn send_to(&mut self, body: &Sender<io::Result<Vec<u8>>>) {
        loop {
            let mut piece = Vec::with_capacity(PIECE);
            let read = timeout(NOTHING, self.out.read_buf(&mut piece)).await;
            let is_good = match read {
                Ok(Ok(0)) => self.is_done().await,
                read => matches!(read, Ok(Ok(_))),
            };
            if is_good && piece.is_empty() {
                return;
            }
            // Something is wrong, and it must not look as if this were all of it.
            let piece = if is_good { Ok(piece) } else { Err(io::Error::other("a broken zip")) };
            if !matches!(timeout(PAUSE, body.send(piece)).await, Ok(Ok(()))) || !is_good {
                return;
            }
        }
    }
}

pub fn cannot() -> ApiError {
    let text = "This file is damaged, or it is of a kind that Raff cannot look into.";
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, text)
}
