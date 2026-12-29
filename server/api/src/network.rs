//! Files as a network drive, for file managers and other programs (WebDAV, RFC 4918). The library
//! speaks the protocol. Here is what its words mean in Raff: a path is looked up name by name, a
//! deletion goes into the trash, a file that is written again gets a newer version.
//!
//! A program logs in with its own password. It opens nothing else, and stands in the list of
//! devices, where it can be cancelled. Browsers get nothing here, so no website can use a password
//! that a browser remembers.

use std::collections::{BTreeSet, HashMap};
use std::fmt::{self, Debug};
use std::io::SeekFrom;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use axkit::axum::Router;
use axkit::axum::body::{Body, Bytes};
use axkit::axum::extract::{FromRequestParts, Request};
use axkit::axum::http::{HeaderMap, HeaderValue, Method, header, request::Parts};
use axkit::axum::response::{IntoResponse, Redirect, Response};
use axkit::axum::routing::any;
use axkit::prelude::*;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use dav_server::davpath::DavPath;
use dav_server::fs::{
    DavDirEntry, DavFile, DavFileSystem, DavMetaData, DavProp, FsError, FsFuture, FsResult,
    FsStream, OpenOptions, ReadDirMeta,
};
use dav_server::ls::{DavLock, DavLockSystem, LsFuture};
use dav_server::{DavHandler, DavMethod, DavMethodSet};
use futures_util::{FutureExt, StreamExt, stream};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use raff_core::disk::{Content, Disk, Fingerprint, Writer, hex};
use raff_core::{key, name};
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::drives::{self, Drive};
use raff_db::files::{self, After, Node};
use raff_db::network::{self, Entry, Lock};
use raff_db::saving::{self, Arriving, IfExists};
use raff_db::{Db, lists, news, sessions};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use tokio::runtime::Handle;
use tokio::sync::OnceCell;
use uuid::Uuid;
use xmltree::Element;

use crate::device::{Client, LoggedIn};
use crate::downloads::send;
use crate::files::{copy_into, gone, hold_item, make_folder, need, need_folder, put_item, taken};
use crate::limits::Limits;
use crate::saving::{
    Arrived, New, disk_error, forget, must_fit, must_fit_on, replace_with, save, save_version,
};
use crate::scanning::Scanning;
use crate::trash::{KeepDays, throw_away};

const PREFIX: &str = "/dav";
/// These names never change with the language: programs keep the whole path.
const MY_FILES: &str = "My files";
const SHARED: &str = "Shared with me";
/// So many lines of a list are in the memory at once.
const PART: i64 = 1000;
/// After so many bytes of an upload of unknown length: does it still fit?
const LOOK_AFTER: u64 = 64 * 1024 * 1024;
/// A program renews its lock before that. If it crashed, others wait no longer.
const LONGEST_LOCK: Duration = Duration::from_mins(10);
/// So many programs can share a lock. A program that forgets its own ones makes no endless list.
const MOST_LOCKS: usize = 100;
/// What a program says about itself in a lock.
const LONGEST_OWNER: usize = 1000;

pub fn routes() -> Router {
    Router::new()
        .route(PREFIX, any(answer))
        .route("/dav/", any(answer))
        .route("/dav/{*path}", any(answer))
}

#[derive(Deserialize, ToSchema)]
struct NewProgram {
    /// How its owner recognizes it in the list of devices.
    name: String,
}

#[derive(Serialize, ToSchema)]
struct Program {
    /// Shown only now. Nobody can read it again.
    password: String,
}

/// Makes a password for one program that opens the files as a network drive, at `/dav`. The program
/// is a line in the list of devices. Cancel it there, and it is out.
#[post("/api/programs")]
async fn add_program(
    State(db): State<Db>,
    me: LoggedIn,
    Json(new): Json<NewProgram>,
) -> ApiResult<Json<Program>> {
    me.must_be_confirmed()?;
    let name = new.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad_request("What is the name of the program?"));
    }
    let password = key::to_type(4)?;
    let mut tx = db.begin().await?;
    me.lock(&mut tx).await?;
    let method = sessions::method(&mut *tx, me.session.id).await?.ok_or_else(gone)?;
    let new = sessions::New {
        person: me.session.person,
        key_hash: &key::fingerprint(&key::typed(&password)),
        kind: sessions::Kind::Webdav,
        method,
        is_fresh: false,
        name,
        user_agent: "",
        ip: me.client.ip,
    };
    let session = sessions::start(&mut *tx, new).await?;
    news::new_device(&mut *tx, me.session.person, session, name, me.client.ip).await?;
    let detail = json!({ "device": name });
    actions::add(&mut *tx, me.who(), What::ProgramAdded, detail).await?;
    tx.commit().await?;
    Ok(Json(Program { password }))
}

/// A program that showed its password.
struct Known(LoggedIn);

impl<S: Send + Sync> FromRequestParts<S> for Known {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let asked =
            |name| parts.headers.get(name).and_then(|value: &HeaderValue| value.to_str().ok());
        // Only browsers send these, and no website can leave them out.
        if asked("sec-fetch-mode") == Some("navigate") {
            return Err(Redirect::to("/settings#programs").into_response());
        }
        if parts.headers.keys().any(|name| name.as_str().starts_with("sec-fetch-")) {
            return Err(ApiError::forbidden("This address is not for browsers.").into_response());
        }
        let asks = async {
            let State(db) = State::<Db>::from_request_parts(parts, state).await?;
            let client = Client::from_request_parts(parts, state).await?;
            let Some(password) = password(&parts.headers) else { return Ok(None) };
            let hash = key::fingerprint(&key::typed(&password));
            let Some(session) = sessions::check(&db, &hash, client.ip, true).await? else {
                let State(limits) = State::<Limits>::from_request_parts(parts, state).await?;
                limits.one_more_visit(client.ip)?;
                return Ok(None);
            };
            if session.write_use {
                sessions::used(&db, session.id, client.ip).await?;
            }
            Ok::<_, ApiError>(Some(Self(LoggedIn { session, client })))
        };
        match asks.await {
            Ok(Some(program)) => Ok(program),
            Ok(None) => {
                let how = [(header::WWW_AUTHENTICATE, r#"Basic realm="Raff", charset="UTF-8""#)];
                let text = "Make a password for this program in the settings of Raff.";
                Err((how, ApiError::unauthorized(text)).into_response())
            }
            Err(error) => Err(error.into_response()),
        }
    }
}

/// The password alone says who it is. The name before it is only there because programs ask for one.
fn password(headers: &HeaderMap) -> Option<String> {
    let line = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (kind, both) = line.split_once(' ')?;
    let both = kind.eq_ignore_ascii_case("basic").then(|| BASE64_STANDARD.decode(both.trim()));
    let both = String::from_utf8(both?.ok()?).ok()?;
    both.split_once(':').map(|(_, password)| password.to_owned())
}

async fn answer(
    State(db): State<Db>,
    State(disk): State<Disk>,
    State(scanning): State<Scanning>,
    State(KeepDays(days)): State<KeepDays>,
    Known(me): Known,
    mut request: Request,
) -> Response {
    // A condition may name a file by its path alone, but the library knows only whole addresses.
    if let Some(line) = request.headers_mut().get_mut("if")
        && let Some(whole) = line.to_str().ok().map(|line| line.replace("</", "<http://raff/"))
        && let Ok(whole) = HeaderValue::try_from(whole)
    {
        *line = whole;
    }
    let seconds = request.headers().get("x-oc-mtime");
    let seconds: Option<i64> = seconds.and_then(|value| value.to_str().ok()?.parse().ok());
    if seconds.is_some_and(|seconds| seconds < 0) {
        request.headers_mut().remove("x-oc-mtime"); // for the library, nothing was before 1970
    }
    let headers = request.headers();
    let method = request.method().clone();
    let is_copy = method.as_str() == "COPY";
    let visit = Visit(Arc::new(Inside {
        db,
        disk,
        scanning,
        days,
        me,
        changed_at: seconds.and_then(|at| OffsetDateTime::from_unix_timestamp(at).ok()),
        knows_version: headers.contains_key(header::IF_MATCH),
        is_copy,
        keys: Mutex::default(),
        tops: OnceCell::new(),
        shared: OnceCell::new(),
        any_lock: OnceCell::new(),
        known: Mutex::default(),
        listed: Mutex::default(),
        problem: Mutex::default(),
    }));
    if matches!(method, Method::GET | Method::HEAD)
        && let Ok(path) = DavPath::from_uri(request.uri())
        && let Some(answer) = visit.download(&path, headers).await
    {
        return answer.unwrap_or_else(IntoResponse::into_response);
    }
    // A file is written as a whole. To take a part for all of it would destroy the rest.
    if headers.contains_key(header::CONTENT_RANGE) {
        let text = "A file has to come as a whole.";
        return ApiError::new(StatusCode::NOT_IMPLEMENTED, text).into_response();
    }
    // The library would do it without the condition.
    if headers.get("if").is_some_and(|line| !line.to_str().is_ok_and(is_whole)) {
        return ApiError::bad_request("This condition is not complete.").into_response();
    }
    let mut methods = DavMethodSet::all();
    methods.remove(DavMethod::Patch);
    let library = DavHandler::builder()
        .strip_prefix(PREFIX)
        .filesystem(Box::new(visit.clone()))
        .locksystem(Box::new(visit.clone()))
        .methods(methods)
        .build_handler();
    // Whatever packs the answer may ask once more after the end, and the library does not like that.
    let answer = library.handle(request).await;
    let mut answer = answer.map(|body| Body::from_stream(body.fuse()));
    // It promises more than it is allowed to do here.
    if let Some(can) = answer.headers_mut().get_mut("dav") {
        *can = HeaderValue::from_static("1, 2, 3");
    }
    let problem = visit.lock(|it| &it.problem).take();
    let is_error = answer.status().is_client_error() || answer.status().is_server_error();
    match problem.filter(|_| is_error) {
        // What Raff says is more exact than what the library can tell.
        Some(mut problem) => {
            // For a program "conflict" means that the folder is missing, and nothing else.
            problem.status = match (problem.status, method) {
                (StatusCode::CONFLICT, Method::PUT) => StatusCode::PRECONDITION_FAILED,
                (StatusCode::CONFLICT, _) => StatusCode::FORBIDDEN,
                (StatusCode::NOT_FOUND, Method::PUT) => StatusCode::CONFLICT,
                (status, _) => status,
            };
            problem.into_response()
        }
        None => answer,
    }
}

/// Whether everything that is opened in a condition is also closed.
fn is_whole(condition: &str) -> bool {
    let count = |sign: char| condition.matches(sign).count();
    let pairs = [('(', ')'), ('<', '>'), ('[', ']')];
    let begins =
        ["(", "<http://", "<https://"].iter().any(|it| condition.trim_start().starts_with(it));
    begins && count('(') > 0 && pairs.iter().all(|&(open, close)| count(open) == count(close))
}

/// One request of a program.
#[derive(Clone)]
struct Visit(Arc<Inside>);

struct Inside {
    db: Db,
    disk: Disk,
    scanning: Scanning,
    days: i32,
    me: LoggedIn,
    /// When the file that comes was changed on the device.
    changed_at: Option<OffsetDateTime>,
    /// The program says which version it began with.
    knows_version: bool,
    /// The library wants to delete what is in the way of a copy, and only then it copies. Here both
    /// is one step, so that nothing is lost if the copy does not work.
    is_copy: bool,
    /// The locks that the program has the keys for.
    keys: Mutex<Vec<String>>,
    /// What is at the top: my own drive and the shared ones, each with the name it has here.
    tops: OnceCell<Vec<(String, Drive)>>,
    /// What others share with me, each with the name it has here.
    shared: OnceCell<Vec<(String, Entry)>>,
    any_lock: OnceCell<bool>,
    /// The library asks for the same path again and again.
    known: Mutex<HashMap<Vec<String>, Place>>,
    listed: Mutex<Listed>,
    /// Why something did not work.
    problem: Mutex<Option<ApiError>>,
}

/// The locks of everything in the folder that is being listed, so nobody asks for each line.
#[derive(Default)]
struct Listed {
    folder: Vec<String>,
    /// Those of the folder and above it that count for everything in it.
    above: Vec<Lock>,
    here: HashMap<String, Vec<Lock>>,
}

#[derive(Clone)]
enum Place {
    /// The list of drives.
    Top,
    /// The list of what others share with me.
    Shared,
    Real(Node, Box<Entry>),
}

/// The names from the top down to something. None of them is empty.
fn names(path: &DavPath) -> FsResult<Vec<String>> {
    let names = path.as_bytes().split(|&letter| letter == b'/').filter(|name| !name.is_empty());
    let names = names.map(|name| str::from_utf8(name).map(name::normal));
    names.collect::<Result<_, _>>().map_err(|_| FsError::NotFound)
}

/// The same path as the library writes it.
fn path_of(names: &[String]) -> Option<DavPath> {
    let names =
        names.iter().map(|name| format!("/{}", utf8_percent_encode(name, NON_ALPHANUMERIC)));
    let mut path = DavPath::new(&format!("{PREFIX}{}", names.collect::<String>())).ok()?;
    path.set_prefix(PREFIX).ok()?;
    Some(path)
}

/// Each with a name of its own that can be in a path. If several have the same one, they all get a
/// bit of their ID. A number would go to another one as soon as the first is gone, and then a
/// program writes into the wrong folder.
fn with_names<T>(taken: &[&str], all: Vec<(String, Uuid, T)>) -> Vec<(String, T)> {
    let plain = |name: &str| {
        name::checked(&name.replace(['/', '\0'], "-")).unwrap_or_else(|| "Drive".into())
    };
    let mut times: HashMap<String, usize> = taken.iter().map(|&it| (it.to_owned(), 1)).collect();
    for (name, ..) in &all {
        *times.entry(plain(name)).or_default() += 1;
    }
    let one = |(name, id, it): (String, Uuid, T)| {
        let name = plain(&name);
        if times.get(&name) == Some(&1) {
            return (name, it);
        }
        let id = id.simple().to_string();
        let (first, ending) = name::split(&name);
        let ending = ending.map(|ending| format!(".{ending}")).unwrap_or_default();
        let end = format!(" ({}){ending}", id.get(id.len() - 4..).unwrap_or(&id));
        (name::with_end(first, &end), it)
    };
    all.into_iter().map(one).collect()
}

/// Programs take this sign for a "/". Its wide sister looks the same and does no harm.
fn shown_name(name: &str) -> String {
    name.replace('\\', "＼")
}

/// The calendar of the protocol begins in 1970.
fn date(at: OffsetDateTime) -> SystemTime {
    at.max(OffsetDateTime::UNIX_EPOCH).into()
}

impl Visit {
    fn lock<T>(&self, which: fn(&Inside) -> &Mutex<T>) -> MutexGuard<'_, T> {
        which(&self.0).lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn person(&self) -> Uuid {
        self.0.me.session.person
    }

    /// Remembers what went wrong, for the answer.
    fn says(&self, error: impl Into<ApiError>) -> FsError {
        let error = error.into();
        let same = match error.status {
            StatusCode::NOT_FOUND => FsError::NotFound,
            StatusCode::INSUFFICIENT_STORAGE => FsError::InsufficientStorage,
            status if status.is_server_error() => FsError::GeneralFailure,
            _ => FsError::Forbidden,
        };
        *self.lock(|it| &it.problem) = Some(error);
        same
    }

    async fn tops(&self) -> ApiResult<&[(String, Drive)]> {
        let load = async || {
            let drives = drives::of_person(&self.0.db, self.person()).await?.into_iter();
            let (mine, others): (Vec<_>, Vec<_>) = drives.partition(|drive| drive.is_mine);
            let others = others.into_iter().map(|it| (it.name.clone(), it.folder, it)).collect();
            let mine = mine.into_iter().map(|drive| (MY_FILES.to_owned(), drive));
            Ok(mine.chain(with_names(&[MY_FILES, SHARED], others)).collect())
        };
        self.0.tops.get_or_try_init(load).await.map(Vec::as_slice)
    }

    async fn shared(&self) -> ApiResult<&[(String, Entry)]> {
        let load = async || {
            let ids = lists::shared_with(&self.0.db, self.person()).await?;
            let entries = network::some(&self.0.db, &ids).await?.into_iter();
            Ok(with_names(&[], entries.map(|it| (it.name.clone(), it.id, it)).collect()))
        };
        self.0.shared.get_or_try_init(load).await.map(Vec::as_slice)
    }

    /// Nothing if it is not there, or if this person may not open it.
    async fn look(&self, names: &[String]) -> ApiResult<Option<Place>> {
        if let Some(place) = self.lock(|it| &it.known).get(names) {
            return Ok(Some(place.clone()));
        }
        let mut place = self.find(names).await?;
        if place.is_none() && names.iter().any(|name| name.contains('＼')) {
            let names: Vec<_> = names.iter().map(|name| name.replace('＼', "\\")).collect();
            place = self.find(&names).await?;
        }
        if let Some(place @ Place::Real(..)) = &place {
            self.lock(|it| &it.known).insert(names.to_vec(), place.clone());
        }
        Ok(place)
    }

    async fn find(&self, names: &[String]) -> ApiResult<Option<Place>> {
        let (from, rest) = match names {
            [] => return Ok(Some(Place::Top)),
            [first] if first == SHARED => return Ok(Some(Place::Shared)),
            [first, second, rest @ ..] if first == SHARED => {
                let shared = self.shared().await?.iter().find(|(name, _)| name == second);
                (shared.map(|(_, entry)| entry.id), rest)
            }
            [first, rest @ ..] => {
                let top = self.tops().await?.iter().find(|(name, _)| name == first);
                (top.map(|(_, drive)| drive.folder), rest)
            }
        };
        let Some(from) = from else { return Ok(None) };
        let found = network::find(&self.0.db, self.person(), from, rest).await?;
        Ok(found.map(|(node, entry)| Place::Real(node, entry.into())))
    }

    async fn place(&self, names: &[String]) -> FsResult<Place> {
        self.look(names).await.map_err(|e| self.says(e))?.ok_or(FsError::NotFound)
    }

    /// A real file or folder. Nobody changes the lists at the top from here.
    async fn real(&self, names: &[String]) -> FsResult<(Node, Entry)> {
        match self.place(names).await? {
            Place::Real(node, entry) => Ok((node, *entry)),
            Place::Top | Place::Shared => Err(self.says(nothing_here())),
        }
    }

    /// The folder that something new goes to, and its name there.
    async fn into<'a>(&self, names: &'a [String]) -> FsResult<(Node, &'a str)> {
        let Some((name, above)) = names.split_last() else {
            return Err(self.says(nothing_here()));
        };
        let (folder, _) = self.real(above).await?;
        if folder.is_folder { Ok((folder, name)) } else { Err(FsError::NotFound) }
    }

    /// Something is different now.
    fn forget(&self) {
        self.lock(|it| &it.known).clear();
    }

    /// The bytes of a file. Nothing if there is none, or if it is a folder.
    async fn download(&self, path: &DavPath, headers: &HeaderMap) -> Option<ApiResult<Response>> {
        let names = names(path).ok()?;
        let names = names.strip_prefix(&[PREFIX.trim_matches('/').to_owned()][..])?;
        let (node, entry) = match self.look(names).await {
            Ok(Some(Place::Real(node, entry))) if !entry.is_folder => (node, entry),
            Ok(_) => return None,
            Err(error) => return Some(Err(error)),
        };
        let answer = async {
            let inside = &*self.0;
            let content = files::content(&inside.db, self.person(), node.id, None, inside.days);
            let content = content.await?.ok_or_else(gone)?;
            inside.scanning.may_open(&content)?;
            let mut answer = send(&inside.disk, &node.name, &content, headers).await?;
            let changed_at = httpdate::fmt_http_date(date(entry.changed_at));
            let changed_at = HeaderValue::try_from(changed_at).map_err(ApiError::internal)?;
            answer.headers_mut().insert(header::LAST_MODIFIED, changed_at);
            Ok(answer)
        };
        Some(answer.await)
    }

    /// Takes the bytes of a file, new or not. Without `keys` it is the empty file of a lock.
    async fn receive(
        &self,
        names: &[String],
        how: &OpenOptions,
        keys: Option<Vec<String>>,
    ) -> FsResult<Upload> {
        let there = self.look(names).await.map_err(|e| self.says(e))?;
        if how.create_new && there.is_some() || !how.create && there.is_none() {
            return Err(FsError::Exists);
        }
        let there = match there {
            Some(Place::Real(node, entry)) if !entry.is_folder => Some((node, entry)),
            Some(_) => {
                return Err(self.says(ApiError::new(
                    StatusCode::METHOD_NOT_ALLOWED,
                    "There is a folder with this name.",
                )));
            }
            None => None,
        };
        let begin = async {
            let (db, disk, me) = (&self.0.db, &self.0.disk, &self.0.me);
            let (drive, to) = match there {
                Some((node, entry)) if self.0.knows_version => {
                    (node.drive, To::Newer(node.id, entry.version))
                }
                Some((node, _)) => {
                    // Somebody can share only this one file with me, and not its folder.
                    let folder = match node.parent {
                        Some(folder) => need_folder(db, me, folder, Level::Edit).await.ok(),
                        None => None,
                    };
                    let to = folder.map(|folder| To::Folder(folder.id, node.name.clone()));
                    (node.drive, to.unwrap_or(To::Newer(node.id, None)))
                }
                None => {
                    let (folder, name) = self.into(names).await.map_err(|_| no_folder())?;
                    let name = name::checked(name);
                    let name =
                        name.ok_or_else(|| ApiError::bad_request("No file can have this name."))?;
                    (folder.drive, To::Folder(folder.id, name))
                }
            };
            let level = |id| need(db, me, id, Level::Edit);
            match &to {
                To::Folder(id, _) | To::Newer(id, _) => level(*id).await?,
            };
            must_fit(db, disk, drive, how.size.unwrap_or(1)).await?;
            let on_disk = saving::begin(db, "").await?;
            let writer = disk.create(&on_disk.path).await.map_err(disk_error)?;
            Ok::<_, ApiError>(Upload {
                visit: self.clone(),
                names: names.to_vec(),
                keys,
                is_new: how.create_new,
                began: Instant::now(),
                drive,
                to,
                expected: how.size,
                on_disk: Some(on_disk),
                writer: Some(writer),
                fingerprint: Fingerprint::default(),
                looked_at: 0,
            })
        };
        begin.await.map_err(|e| self.says(e))
    }

    async fn is_anything_locked(&self) -> ApiResult<bool> {
        let ask = async || Ok(network::any_lock(&self.0.db).await?);
        self.0.any_lock.get_or_try_init(ask).await.copied()
    }

    /// The locks that count for this path, also if nothing is there yet.
    async fn locks_on(&self, names: &[String]) -> ApiResult<Vec<Lock>> {
        if let Some(Place::Real(node, _)) = self.look(names).await? {
            return Ok(network::locks_on(&self.0.db, node.id).await?);
        }
        let Some((_, above)) = names.split_last() else { return Ok(vec![]) };
        let Some(Place::Real(folder, _)) = self.look(above).await? else { return Ok(vec![]) };
        let mut locks = network::locks_on(&self.0.db, folder.id).await?;
        // Also a lock of only the folder counts, because its list would change.
        locks.retain(|lock| lock.is_deep || lock.above == 0);
        locks.iter_mut().for_each(|lock| lock.above += 1);
        Ok(locks)
    }

    /// The same lock as the library wants to see it, for whoever asked with this path.
    fn shown(&self, lock: &Lock, asked: &DavPath) -> DavLock {
        let names = names(asked).unwrap_or_default();
        let above = usize::try_from(lock.above).unwrap_or(0);
        // I may not see the folder that somebody locked, only the one that I came through.
        let kept = names.len().checked_sub(above).filter(|&kept| kept > 0).unwrap_or(names.len());
        let path = names.get(..kept).and_then(path_of);
        let left = lock.ends_at - OffsetDateTime::now_utc();
        let left = Duration::from_secs(left.whole_seconds().max(0).cast_unsigned());
        DavLock {
            token: lock.id.urn().to_string(),
            path: Box::new(path.unwrap_or_else(|| asked.clone())),
            principal: None,
            owner: Element::parse(lock.owner.as_bytes()).ok().map(Box::new),
            timeout_at: Some(lock.ends_at.into()),
            timeout: Some(left),
            shared: lock.is_shared,
            deep: lock.is_deep,
        }
    }

    async fn lock_it(
        &self,
        names: &[String],
        owner: &str,
        timeout: Option<Duration>,
        how: (bool, bool),
    ) -> ApiResult<Result<Lock, Lock>> {
        let (db, me) = (&self.0.db, &self.0.me);
        let node = match self.look(names).await? {
            Some(Place::Real(node, _)) => node,
            Some(_) => return Err(nothing_here()),
            None => {
                // The name is taken from now on, by an empty file.
                let mut locks = self.locks_on(names).await?.into_iter();
                if let Some(lock) = locks.find(|lock| !(lock.is_shared && how.0)) {
                    return Ok(Err(lock));
                }
                let how = OpenOptions { write: true, create: true, ..OpenOptions::default() };
                let is_there = async {
                    self.receive(names, &how, None).await?.save().await?;
                    self.real(names).await
                };
                let said = |_| self.lock(|it| &it.problem).clone().unwrap_or_else(no_folder);
                is_there.await.map_err(said)?.0
            }
        };
        need(db, me, node.id, Level::Edit).await?;
        let mut tx = db.begin().await?;
        network::one_by_one(&mut *tx, node.drive).await?;
        let mut others = network::locks_on(&mut *tx, node.id).await?;
        if others.len() >= MOST_LOCKS {
            return Err(ApiError::conflict("There are too many locks on this file."));
        }
        if node.is_folder && how.1 {
            others.extend(network::locks_in(&mut *tx, node.id).await?);
        }
        if let Some(other) = others.into_iter().find(|other| !(other.is_shared && how.0)) {
            return Ok(Err(other));
        }
        let time = seconds(timeout);
        let lock = network::lock(&mut *tx, node.id, self.person(), owner, how, time).await?;
        tx.commit().await?;
        Ok(Ok(lock))
    }

    /// Whether a lock with this key counts here, no matter whose it is.
    async fn is_key(&self, names: &[String], keys: &[String]) -> ApiResult<bool> {
        let locks = self.locks_on(names).await?;
        Ok(locks.iter().any(|lock| keys.contains(&lock.id.urn().to_string())))
    }

    /// Nothing if whoever shows these keys may change it. If it `goes`, then with everything in it,
    /// and the list of the folder it is in changes too.
    async fn locked_by_others(
        &self,
        names: &[String],
        goes: bool,
        keys: &[String],
    ) -> ApiResult<Option<Lock>> {
        let mut locks = self.locks_on(names).await?;
        if goes && let Some(Place::Real(node, _)) = self.look(names).await? {
            if let Some(folder) = node.parent {
                let mut above = network::locks_on(&self.0.db, folder).await?;
                above.retain(|lock| !lock.is_deep);
                above.iter_mut().for_each(|lock| lock.above += 1);
                locks.extend(above);
            }
            if node.is_folder {
                locks.extend(network::locks_in(&self.0.db, node.id).await?);
            }
        }
        let is_mine =
            |lock: &Lock| lock.person == self.person() && keys.contains(&lock.id.urn().to_string());
        // Of several that share a lock, one of theirs is enough.
        let held: BTreeSet<_> = locks.iter().filter(|it| is_mine(it)).map(|it| it.node).collect();
        let is_free = |lock: &Lock| is_mine(lock) || lock.is_shared && held.contains(&lock.node);
        Ok(locks.into_iter().find(|lock| !is_free(lock)))
    }

    /// While a file was coming, somebody else can have locked it.
    async fn still_free(&self, names: &[String], keys: &[String]) -> ApiResult<()> {
        self.forget();
        if network::any_lock(&self.0.db).await?
            && self.locked_by_others(names, false, keys).await?.is_some()
        {
            let text = "Another program is changing this file.";
            return Err(ApiError::new(StatusCode::LOCKED, text));
        }
        Ok(())
    }

    /// If something is there already, it goes into the trash in the same step.
    async fn put(&self, from: &[String], to: &[String], over: Option<Uuid>) -> FsResult<()> {
        let (node, _) = self.real(from).await?;
        // With only a new name, it may stay in a folder that this person cannot open.
        let same = from.split_last().map(|it| it.1) == to.split_last().map(|it| it.1);
        let (folder, name) = match to.split_last() {
            Some((name, _)) if same => (None, name.as_str()),
            _ => self.into(to).await.map(|(folder, name)| (Some(folder.id), name))?,
        };
        let moved = put_item(&self.0.db, &self.0.me, node.id, (folder, Some(name)), over).await;
        self.forget();
        moved.map_err(|e| self.says(e))?;
        network::unlock_all(&self.0.db, node.id).await.map_err(|e| self.says(e))
    }

    /// The old file stays the same one for Raff, with its versions, links and stars, and what is new
    /// becomes its newest version. Nothing if these two cannot do that.
    async fn replace(&self, new: &Place, old: &Place, moves: bool) -> Option<FsResult<()>> {
        let (Place::Real(new, entry), Place::Real(old, _)) = (new, old) else { return None };
        if new.id == old.id || new.is_folder || old.is_folder || new.drive != old.drive {
            return None;
        }
        let Inside { db, scanning, me, days, .. } = &*self.0;
        let new = (new.id, entry.changed_at, moves);
        let done = replace_with(db, scanning, me, old.id, new, *days).await;
        self.forget();
        Some(done.map_err(|e| self.says(e)))
    }

    async fn shown_locks(&self, path: &DavPath) -> ApiResult<Vec<DavLock>> {
        let names = names(path).map_err(|_| gone())?;
        if !self.is_anything_locked().await? {
            return Ok(vec![]);
        }
        if let Some((name, above)) = names.split_last() {
            let listed = self.lock(|it| &it.listed);
            if listed.folder == above && !above.is_empty() {
                let here = listed.here.get(name).into_iter().flatten();
                return Ok(listed
                    .above
                    .iter()
                    .chain(here)
                    .map(|it| self.shown(it, path))
                    .collect());
            }
        }
        let locks = self.locks_on(&names).await?;
        Ok(locks.iter().map(|lock| self.shown(lock, path)).collect())
    }

    /// Before a list: which of its lines are locked?
    async fn list_locks(
        &self,
        names: &[String],
        folder: Uuid,
    ) -> ApiResult<HashMap<Uuid, Vec<Lock>>> {
        let mut all: HashMap<Uuid, Vec<Lock>> = HashMap::new();
        if !self.is_anything_locked().await? {
            return Ok(all);
        }
        let mut above = network::locks_on(&self.0.db, folder).await?;
        above.retain(|lock| lock.is_deep);
        above.iter_mut().for_each(|lock| lock.above += 1);
        for lock in network::locks_in(&self.0.db, folder).await? {
            all.entry(lock.node).or_default().push(lock);
        }
        let folder = names.to_vec();
        *self.lock(|it| &it.listed) = Listed { folder, above, here: HashMap::new() };
        Ok(all)
    }

    async fn list(&self, names: Vec<String>) -> FsResult<FsStream<Box<dyn DavDirEntry>>> {
        let folder = match self.place(&names).await? {
            Place::Top => {
                let all = async {
                    let tops = self.tops().await?;
                    let ids: Vec<_> = tops.iter().map(|(_, drive)| drive.folder).collect();
                    let entries = network::some(&self.0.db, &ids).await?;
                    let has_shared = !self.shared().await?.is_empty();
                    let lines = tops.iter().filter_map(|(name, drive)| {
                        let entry = entries.iter().find(|entry| entry.id == drive.folder)?;
                        Some(Line::of(name, entry))
                    });
                    let shared = Line { name: SHARED.into(), about: About::list() };
                    let shared = has_shared.then_some(shared);
                    Ok::<_, ApiError>(lines.chain(shared).collect::<Vec<_>>())
                };
                return Ok(lines(all.await.map_err(|e| self.says(e))?));
            }
            Place::Shared => {
                let shared = self.shared().await.map_err(|e| self.says(e))?;
                return Ok(lines(
                    shared.iter().map(|(name, entry)| Line::of(name, entry)).collect(),
                ));
            }
            Place::Real(node, _) if node.is_folder => node.id,
            Place::Real(..) => return Err(FsError::Forbidden),
        };
        let locks = self.list_locks(&names, folder).await.map_err(|e| self.says(e))?;
        let parts = stream::unfold(Some((self.clone(), After::default())), move |at| {
            let locks = locks.clone();
            async move {
                let (visit, after) = at?;
                let part = network::list(&visit.0.db, folder, &after, PART).await;
                let part = match part {
                    Ok(part) => part,
                    Err(error) => return Some((vec![Err(visit.says(error))], None)),
                };
                if !locks.is_empty() {
                    let mut listed = visit.lock(|it| &it.listed);
                    listed.here = part
                        .iter()
                        .filter_map(|it| Some((shown_name(&it.name), locks.get(&it.id)?.clone())))
                        .collect();
                }
                let next = part.last().filter(|_| part.len() as i64 == PART).map(After::from);
                let lines = part.iter().map(|it| Ok(Line::of(&it.name, it).boxed())).collect();
                Some((lines, next.map(|next| (visit, next))))
            }
        });
        Ok(Box::pin(parts.flat_map(|part: Vec<_>| stream::iter(part))))
    }
}

fn lines(all: Vec<Line>) -> FsStream<Box<dyn DavDirEntry>> {
    Box::pin(stream::iter(all.into_iter().map(|line| Ok(line.boxed()))))
}

fn seconds(timeout: Option<Duration>) -> f64 {
    timeout.unwrap_or(LONGEST_LOCK).min(LONGEST_LOCK).as_secs_f64()
}

fn nothing_here() -> ApiError {
    ApiError::forbidden("These are lists of Raff. Open one of the folders in them.")
}

fn no_folder() -> ApiError {
    ApiError::not_found("The folder is missing.")
}

/// What the library asks about a file or folder.
#[derive(Debug, Clone)]
struct About {
    is_folder: bool,
    bytes: u64,
    created_at: Option<SystemTime>,
    changed_at: Option<SystemTime>,
    hash: Option<String>,
}

impl About {
    /// One that Raff made up, so it has no dates.
    fn list() -> Self {
        Self { is_folder: true, bytes: 0, created_at: None, changed_at: None, hash: None }
    }

    fn of(entry: &Entry) -> Self {
        Self {
            is_folder: entry.is_folder,
            bytes: entry.bytes.cast_unsigned(),
            created_at: Some(date(entry.created_at)),
            changed_at: Some(date(entry.changed_at)),
            hash: entry.hash.as_deref().map(hex),
        }
    }
}

impl DavMetaData for About {
    fn len(&self) -> u64 {
        self.bytes
    }

    fn modified(&self) -> FsResult<SystemTime> {
        self.changed_at.ok_or(FsError::NotImplemented)
    }

    fn created(&self) -> FsResult<SystemTime> {
        self.created_at.ok_or(FsError::NotImplemented)
    }

    fn is_dir(&self) -> bool {
        self.is_folder
    }

    fn is_symlink(&self) -> bool {
        false
    }

    /// The same as every download has.
    fn etag(&self) -> Option<String> {
        self.hash.clone()
    }
}

struct Line {
    name: String,
    about: About,
}

impl Line {
    fn of(name: &str, entry: &Entry) -> Self {
        Self { name: shown_name(name), about: About::of(entry) }
    }

    fn boxed(self) -> Box<dyn DavDirEntry> {
        Box::new(self)
    }
}

impl DavDirEntry for Line {
    fn name(&self) -> Vec<u8> {
        self.name.clone().into_bytes()
    }

    fn metadata(&self) -> FsFuture<'_, Box<dyn DavMetaData>> {
        let about: Box<dyn DavMetaData> = Box::new(self.about.clone());
        async { Ok(about) }.boxed()
    }
}

impl DavFileSystem for Visit {
    fn open<'a>(&'a self, path: &'a DavPath, how: OpenOptions) -> FsFuture<'a, Box<dyn DavFile>> {
        async move {
            if !how.write {
                return Err(FsError::NotImplemented); // every download is in `answer` already
            }
            let names = names(path)?;
            // Only somebody who locks a new name does that, and `lock` has made the file.
            if !how.truncate && self.look(&names).await.is_ok_and(|there| there.is_some()) {
                return Ok(Box::new(Nothing) as Box<dyn DavFile>);
            }
            let keys = self.lock(|it| &it.keys).clone();
            Ok(Box::new(self.receive(&names, &how, Some(keys)).await?) as Box<dyn DavFile>)
        }
        .boxed()
    }

    fn read_dir<'a>(
        &'a self,
        path: &'a DavPath,
        _: ReadDirMeta,
    ) -> FsFuture<'a, FsStream<Box<dyn DavDirEntry>>> {
        async move { self.list(names(path)?).await }.boxed()
    }

    fn metadata<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, Box<dyn DavMetaData>> {
        async move {
            let about = match self.place(&names(path)?).await? {
                Place::Real(_, entry) => About::of(&entry),
                Place::Top | Place::Shared => About::list(),
            };
            Ok(Box::new(about) as Box<dyn DavMetaData>)
        }
        .boxed()
    }

    fn symlink_metadata<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, Box<dyn DavMetaData>> {
        DavFileSystem::metadata(self, path)
    }

    fn create_dir<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let names = names(path)?;
            let (folder, name) = self.into(&names).await?;
            match self.look(&names).await.map_err(|e| self.says(e))? {
                Some(Place::Real(node, _)) if self.0.is_copy && !node.is_folder => {
                    return Err(self.says(taken()));
                }
                Some(_) => return Err(FsError::Exists),
                None => {}
            }
            let made = make_folder(&self.0.db, &self.0.me, folder.id, name).await;
            self.forget();
            made.map(drop).map_err(|e| self.says(e))
        }
        .boxed()
    }

    fn remove_dir<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        self.remove_file(path)
    }

    /// Into the trash, as everywhere in Raff. A folder goes with everything in it.
    fn remove_file<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let (node, _) = self.real(&names(path)?).await?;
            if self.0.is_copy {
                return Ok(()); // `copy` does it
            }
            let gone = throw_away(&self.0.db, &self.0.me, node.id).await;
            self.forget();
            gone.map_err(|e| self.says(e))?;
            network::unlock_all(&self.0.db, node.id).await.map_err(|e| self.says(e))
        }
        .boxed()
    }

    fn remove_tree<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        self.remove_file(path)
    }

    fn rename<'a>(&'a self, from: &'a DavPath, to: &'a DavPath) -> FsFuture<'a, ()> {
        async move { self.put(&names(from)?, &names(to)?, None).await }.boxed()
    }

    /// Many programs save like this: first a new file beside the old one, then it takes its place.
    fn rename_replace<'a>(&'a self, from: &'a DavPath, to: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let (from, to) = (names(from)?, names(to)?);
            let (new, old) = (self.place(&from).await?, self.place(&to).await?);
            match self.replace(&new, &old, true).await {
                Some(done) => done,
                None => self.put(&from, &to, Some(self.real(&to).await?.0.id)).await,
            }
        }
        .boxed()
    }

    fn copy<'a>(&'a self, from: &'a DavPath, to: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let (from, to) = (names(from)?, names(to)?);
            let new = self.place(&from).await?;
            let old = self.look(&to).await.map_err(|e| self.says(e))?;
            if let Some(old) = &old
                && let Some(done) = self.replace(&new, old, false).await
            {
                return done;
            }
            let over = if old.is_some() { Some(self.real(&to).await?.0.id) } else { None };
            let (node, _) = self.real(&from).await?;
            let (folder, name) = self.into(&to).await?;
            let to = (folder.id, Some(name));
            let done = copy_into(&self.0.db, &self.0.me, node.id, to, over).await;
            self.forget();
            done.map(drop).map_err(|e| self.says(e))
        }
        .boxed()
    }

    fn copy_tree<'a>(&'a self, from: &'a DavPath, to: &'a DavPath) -> FsFuture<'a, ()> {
        self.copy(from, to)
    }

    fn set_modified<'a>(&'a self, path: &'a DavPath, at: SystemTime) -> FsFuture<'a, ()> {
        async move {
            let (node, entry) = self.real(&names(path)?).await?;
            let since = at.duration_since(SystemTime::UNIX_EPOCH).ok();
            let since = since.and_then(|since| i64::try_from(since.as_secs()).ok());
            let at = since.and_then(|since| OffsetDateTime::from_unix_timestamp(since).ok());
            let at = at.ok_or(FsError::Forbidden)?;
            if node.is_folder || entry.changed_at == at {
                return Ok(());
            }
            let done = async {
                let (mut tx, file, _) =
                    hold_item(&self.0.db, &self.0.me, node.id, None, None, false).await?;
                network::changed_at(&mut *tx, file.id, at).await?;
                changes::add(&mut *tx, file.drive, &[file.id], Kind::Saved).await?;
                Ok::<_, ApiError>(tx.commit().await?)
            };
            let done = done.await;
            self.forget();
            done.map_err(|e| self.says(e))
        }
        .boxed()
    }

    /// Raff keeps no notes of programs. It says so for each of them.
    fn patch_props<'a>(
        &'a self,
        _: &'a DavPath,
        notes: Vec<(bool, DavProp)>,
    ) -> FsFuture<'a, Vec<(StatusCode, DavProp)>> {
        let refused = notes.into_iter().map(|(_, note)| (StatusCode::FORBIDDEN, note)).collect();
        async { Ok(refused) }.boxed()
    }

    /// What is used and what there is, of the drive that this folder is in.
    fn get_quota_at<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, (u64, Option<u64>)> {
        async move {
            let names = names(path)?;
            let tops = self.tops().await.map_err(|e| self.says(e))?;
            let drive = match names.first() {
                Some(first) => tops.iter().find(|(name, _)| name == first),
                None => tops.first(),
            };
            let (_, drive) = drive.ok_or(FsError::GeneralFailure)?;
            let free = self.0.disk.room().await.map_err(|e| self.says(e))?.free;
            let used = drive.used_bytes.cast_unsigned();
            let limit = drive.limit_bytes.map_or(u64::MAX, i64::cast_unsigned);
            Ok((used, Some(limit.min(used + free))))
        }
        .boxed()
    }
}

impl Debug for Visit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Visit")
    }
}

/// A lock that nobody has.
fn nobody(path: &DavPath) -> DavLock {
    DavLock {
        token: String::new(),
        path: Box::new(path.clone()),
        principal: None,
        owner: None,
        timeout_at: None,
        timeout: None,
        shared: false,
        deep: false,
    }
}

/// Locks belong to the file and not to its path, because the same file has another path for
/// everybody it is shared with.
impl DavLockSystem for Visit {
    fn lock(
        &self,
        path: &DavPath,
        _: Option<&str>,
        owner: Option<&Element>,
        timeout: Option<Duration>,
        is_shared: bool,
        is_deep: bool,
    ) -> LsFuture<'_, Result<DavLock, DavLock>> {
        let names = names(path);
        let mut xml = Vec::new();
        let is_written = owner.is_some_and(|owner| owner.write(&mut xml).is_ok());
        let is_written = is_written && xml.len() <= LONGEST_OWNER;
        let owner = String::from_utf8(xml).ok().filter(|_| is_written).unwrap_or_default();
        let (path, how) = (path.clone(), (is_shared, is_deep));
        async move {
            let Ok(names) = names else { return Err(nobody(&path)) };
            match self.lock_it(&names, &owner, timeout, how).await {
                Ok(Ok(lock)) => Ok(self.shown(&lock, &path)),
                Ok(Err(other)) => Err(self.shown(&other, &path)),
                Err(error) => {
                    self.says(error);
                    Err(nobody(&path))
                }
            }
        }
        .boxed()
    }

    fn unlock(&self, _: &DavPath, token: &str) -> LsFuture<'_, Result<(), ()>> {
        let id = Uuid::try_parse(token);
        async move {
            let done = network::unlock(&self.0.db, id.map_err(drop)?, self.person()).await;
            match done {
                Ok(true) => Ok(()),
                Ok(false) => Err(()),
                Err(error) => {
                    self.says(error);
                    Err(())
                }
            }
        }
        .boxed()
    }

    fn refresh(
        &self,
        path: &DavPath,
        token: &str,
        timeout: Option<Duration>,
    ) -> LsFuture<'_, Result<DavLock, ()>> {
        let (id, path) = (Uuid::try_parse(token), path.clone());
        async move {
            let id = id.map_err(drop)?;
            let renew = async {
                let (db, me) = (&self.0.db, &self.0.me);
                let lock = network::renew_lock(db, id, self.person(), seconds(timeout)).await?;
                // Whoever may not change the file any more cannot keep it from others.
                if let Some(lock) = &lock
                    && let Err(error) = need(db, me, lock.node, Level::Edit).await
                {
                    network::unlock(db, id, self.person()).await?;
                    return Err(error);
                }
                Ok::<_, ApiError>(lock)
            };
            match renew.await {
                Ok(lock) => lock.map(|lock| self.shown(&lock, &path)).ok_or(()),
                Err(error) => {
                    self.says(error);
                    Err(())
                }
            }
        }
        .boxed()
    }

    fn check(
        &self,
        path: &DavPath,
        _: Option<&str>,
        is_anybody: bool,
        is_deep: bool,
        keys: &[String],
    ) -> LsFuture<'_, Result<(), DavLock>> {
        let (path, keys) = (path.clone(), keys.to_vec());
        async move {
            let all = async {
                let names = names(&path).map_err(|_| gone())?;
                // A condition of the program: is this still its lock?
                if is_anybody {
                    let is_key = self.is_key(&names, &keys).await?;
                    return Ok(if is_key { Ok(()) } else { Err(nobody(&path)) });
                }
                self.lock(|it| &it.keys).extend_from_slice(&keys);
                if !self.is_anything_locked().await? {
                    return Ok(Ok(()));
                }
                let lock = self.locked_by_others(&names, is_deep, &keys).await?;
                Ok::<_, ApiError>(lock.map_or(Ok(()), |lock| Err(self.shown(&lock, &path))))
            };
            // If nobody can say whether it is locked, then it is.
            all.await.unwrap_or_else(|error| {
                self.says(error);
                Err(nobody(&path))
            })
        }
        .boxed()
    }

    fn discover(&self, path: &DavPath) -> LsFuture<'_, Vec<DavLock>> {
        let path = path.clone();
        async move { self.shown_locks(&path).await.unwrap_or_default() }.boxed()
    }

    /// Whatever moves or deletes something has taken its locks away already.
    fn delete(&self, _: &DavPath) -> LsFuture<'_, Result<(), ()>> {
        async { Ok(()) }.boxed()
    }
}

enum To {
    /// Under this name, new or as the newest version.
    Folder(Uuid, String),
    /// As the newest version of this file. If a version is here, only after that one.
    Newer(Uuid, Option<Uuid>),
}

/// A file that is coming.
struct Upload {
    visit: Visit,
    /// Where the program sees it.
    names: Vec<String>,
    /// Of the locks that the program holds. Without them, this is the empty file of a new lock.
    keys: Option<Vec<String>>,
    /// The program wants it only if nothing has this name.
    is_new: bool,
    began: Instant,
    drive: Uuid,
    to: To,
    /// So many bytes, if the program said so.
    expected: Option<u64>,
    /// Until it is saved. If the connection breaks before, nobody needs it.
    on_disk: Option<Arriving>,
    writer: Option<Writer>,
    fingerprint: Fingerprint,
    looked_at: u64,
}

impl Debug for Upload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Upload")
    }
}

impl Upload {
    async fn write(&mut self, bytes: &[u8]) -> ApiResult<()> {
        let writer = self.writer.as_mut().ok_or_else(gone)?;
        writer.write(bytes).await.map_err(disk_error)?;
        self.fingerprint.add(bytes);
        let here = writer.bytes();
        if here - self.looked_at >= LOOK_AFTER {
            self.looked_at = here;
            must_fit_on(&self.visit.0.disk, 0)?;
            if self.expected.is_none() {
                must_fit(&self.visit.0.db, &self.visit.0.disk, self.drive, here).await?;
            }
        }
        Ok(())
    }

    async fn save(&mut self) -> FsResult<()> {
        let saved = self.save_it().await;
        self.visit.forget();
        saved.map_err(|e| self.visit.says(e))
    }

    async fn save_it(&mut self) -> ApiResult<()> {
        let mut writer = self.writer.take().ok_or_else(gone)?;
        let bytes = writer.bytes();
        if self.expected.is_some_and(|expected| expected != bytes) {
            return Err(ApiError::bad_request("The connection broke."));
        }
        writer.confirm().await.map_err(disk_error)?;
        drop(writer);
        let fingerprint = std::mem::take(&mut self.fingerprint);
        let content = Content { hash: fingerprint.finish(), bytes, position: 0 };
        let Inside { db, disk, me, changed_at, .. } = &*self.visit.0;
        let on_disk = self.on_disk.as_ref().ok_or_else(gone)?;
        // A lot can happen while a big file comes. Perhaps this program was thrown out.
        if self.began.elapsed() > Duration::from_secs(1) {
            me.lock(&mut *db.begin().await?).await?;
        }
        if let Some(keys) = &self.keys {
            self.visit.still_free(&self.names, keys).await?;
        }
        let arrived = Arrived { on_disk, bytes, upload: None };
        match &self.to {
            To::Folder(folder, name) => {
                let is_new = self.is_new || self.keys.is_none();
                let new = New {
                    folders: vec![],
                    name: name.clone(),
                    changed_at: *changed_at,
                    if_exists: if is_new { IfExists::Skip } else { IfExists::NewVersion },
                    content,
                };
                for file in save(db, disk, me, *folder, arrived, &[new]).await? {
                    if let Some(problem) = file.problem {
                        return Err(ApiError::conflict(problem));
                    }
                    if file.id.is_none() && self.is_new {
                        return Err(taken());
                    }
                }
            }
            To::Newer(id, after) => {
                let file = (arrived, &content, *changed_at);
                save_version(db, disk, me, *id, *after, file).await?;
            }
        }
        self.on_disk = None;
        Ok(())
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        // Without a runtime it is cleaned up a day later.
        if let (Some(on_disk), Ok(runtime)) = (self.on_disk.take(), Handle::try_current()) {
            drop(self.writer.take());
            let inside = self.visit.0.clone();
            runtime.spawn(async move { forget(&inside.db, &inside.disk, &on_disk).await });
        }
    }
}

impl DavFile for Upload {
    fn metadata(&mut self) -> FsFuture<'_, Box<dyn DavMetaData>> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn write_buf(&mut self, mut bytes: Box<dyn bytes::Buf + Send>) -> FsFuture<'_, ()> {
        let bytes = bytes.copy_to_bytes(bytes.remaining());
        self.write_bytes(bytes)
    }

    fn write_bytes(&mut self, bytes: Bytes) -> FsFuture<'_, ()> {
        async move {
            let written = self.write(&bytes).await;
            written.map_err(|e| self.visit.says(e))
        }
        .boxed()
    }

    fn read_bytes(&mut self, _: usize) -> FsFuture<'_, Bytes> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn seek(&mut self, _: SeekFrom) -> FsFuture<'_, u64> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn flush(&mut self) -> FsFuture<'_, ()> {
        self.save().boxed()
    }
}

/// A file that is there already and that nobody writes.
#[derive(Debug)]
struct Nothing;

impl DavFile for Nothing {
    fn metadata(&mut self) -> FsFuture<'_, Box<dyn DavMetaData>> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn write_buf(&mut self, _: Box<dyn bytes::Buf + Send>) -> FsFuture<'_, ()> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn write_bytes(&mut self, _: Bytes) -> FsFuture<'_, ()> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn read_bytes(&mut self, _: usize) -> FsFuture<'_, Bytes> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn seek(&mut self, _: SeekFrom) -> FsFuture<'_, u64> {
        async { Err(FsError::NotImplemented) }.boxed()
    }

    fn flush(&mut self) -> FsFuture<'_, ()> {
        async { Ok(()) }.boxed()
    }
}
