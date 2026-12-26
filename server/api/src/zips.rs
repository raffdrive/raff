//! Several files or whole folders in one zip. It is written while it is sent, so it starts at once
//! and never needs much memory, however big it gets.

use std::collections::HashSet;
use std::error::Error;
use std::io::{self, Write};
use std::mem;
use std::sync::{Arc, Mutex, PoisonError};

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::header;
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use raff_core::disk::Disk;
use raff_core::name;
use raff_db::Db;
use raff_db::files::{self, After, Item, Stored};
use raff_db::lists::{self, Found};
use futures_util::stream;
use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc::{self, Sender};
use uuid::Uuid;
use zip::write::{FullFileOptions, SimpleFileOptions, StreamWriter};
use zip::{CompressionMethod, ZipWriter};

use crate::device::LoggedIn;
use crate::downloads::attachment;
use crate::files::gone;
use crate::scanning::Scanning;

/// These are read from the disk and sent at once.
const PIECE: usize = 128 * 1024;
/// So many lines of a folder at once.
const SOME: i64 = 1000;
/// From here on, a zip needs longer numbers. Some old programs do not know them.
const LONG: i64 = u32::MAX as i64;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Deserialize, ToSchema)]
pub struct Several {
    /// Files and folders.
    pub item: Vec<Uuid>,
}

/// Downloads several files and folders as one zip. The website sends this as a form, so the browser
/// saves the answer like any other download.
#[post(
    "/api/zip",
    request_body(content = Several, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, content_type = "application/zip", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn download_zip(
    State(db): State<Db>,
    State(disk): State<Disk>,
    State(scanning): State<Scanning>,
    me: LoggedIn,
    Form(several): Form<Several>,
) -> ApiResult<Response> {
    let person = me.session.person;
    let found = lists::some(&db, person, &several.item).await?;
    Packer { db, disk, scanning, person }.send(found)
}

/// Reads files and folders one after the other.
pub struct Packer {
    pub db: Db,
    pub disk: Disk,
    pub scanning: Scanning,
    /// Who asks. What they may not open yet stays out.
    pub person: Uuid,
}

impl Packer {
    /// The answer with a zip that has these in it, and everything below them.
    pub fn send(self, found: Vec<Found>) -> ApiResult<Response> {
        let name = match found.as_slice() {
            [] => return Err(gone()),
            [one] => format!("{}.zip", one.item.name),
            _ => "Files.zip".to_owned(),
        };
        let items = found.into_iter().map(|found| found.item).collect();
        let (body, pieces) = mpsc::channel(1);
        tokio::spawn(async move {
            // If something goes wrong, the download must not look as if it were complete.
            if let Err(error) = self.pack(items, &body).await
                && !body.is_closed()
            {
                tracing::error!(error, "a zip broke off");
                drop(body.send(Err(io::Error::other(error))).await);
            }
        });
        let pieces =
            stream::unfold(pieces, async |mut pieces| Some((pieces.recv().await?, pieces)));
        let kind = [(header::CONTENT_TYPE, "application/zip")];
        Ok((attachment(&name), kind, Body::from_stream(pieces)).into_response())
    }

    async fn pack(&self, items: Vec<Item>, body: &Sender<io::Result<Bytes>>) -> Result<()> {
        let mut zip = Zip::new(body);
        let mut folders = Vec::new();
        self.add("", items, &mut HashSet::new(), &mut folders, &mut zip).await?;
        while let Some((id, path)) = folders.pop() {
            let (mut names, mut after) = (HashSet::new(), After::default());
            loop {
                let items = files::list(&self.db, Uuid::nil(), id, &after, SOME).await?;
                let Some(last) = items.last() else { break };
                after = last.into();
                self.add(&path, items, &mut names, &mut folders, &mut zip).await?;
            }
        }
        zip.finish().await
    }

    /// Writes the files, and remembers the folders for later.
    async fn add(
        &self,
        at: &str,
        items: Vec<Item>,
        names: &mut HashSet<String>,
        folders: &mut Vec<(Uuid, String)>,
        zip: &mut Zip<'_>,
    ) -> Result<()> {
        let ids: Vec<_> = items.iter().filter(|it| !it.is_folder).map(|it| it.id).collect();
        let mut contents = files::contents(&self.db, self.person, &ids).await?;
        for item in items {
            let path = format!("{at}{}", free(names, &item.name));
            if item.is_folder {
                let path = path + "/";
                zip.writer.add_directory(&*path, options(&item)?)?;
                folders.push((item.id, path));
            } else if let Some(content) = contents.remove(&item.id) {
                match self.open(&content).await {
                    Ok(file) => zip.add(&path, options(&item)?, content.bytes, file).await?,
                    Err(why) => zip.missing.push(format!("{path}: {why}")),
                }
            }
        }
        Ok(())
    }

    async fn open(&self, content: &Stored) -> std::result::Result<impl AsyncRead + use<>, String> {
        self.scanning.may_open(content).map_err(|error| error.message)?;
        let (position, bytes) = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
        self.disk.read(&content.path, position, bytes).await.map_err(|error| {
            tracing::error!(%error, on_disk = content.path, "a file is missing in a zip");
            "The server cannot read it.".to_owned()
        })
    }
}

/// Two files from different folders can have the same name, but not in one zip. And Windows would
/// take a "\" for the end of a folder, and could write somewhere else.
fn free(names: &mut HashSet<String>, wanted: &str) -> String {
    let wanted = wanted.replace('\\', "_");
    let mut name = wanted.clone();
    let mut number = 2;
    while !names.insert(name.clone()) {
        name = name::numbered(&wanted, number);
        number += 1;
    }
    name
}

/// Nothing is made smaller: photos and videos cannot be, and it would only slow everything down.
fn options(item: &Item) -> Result<FullFileOptions<'static, 'static>> {
    let at = item.changed_at.unix_timestamp();
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let options = options.large_file(item.bytes >= LONG);
    Ok(options.with_extended_timestamp(at.try_into().ok(), None, None)?)
}

struct Zip<'a> {
    writer: ZipWriter<StreamWriter<Waiting>>,
    waiting: Waiting,
    body: &'a Sender<io::Result<Bytes>>,
    /// What is not in it, and why.
    missing: Vec<String>,
}

/// What the zip library has written, until it is sent.
#[derive(Clone, Default)]
struct Waiting(Arc<Mutex<Vec<u8>>>);

impl Write for Waiting {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> Zip<'a> {
    fn new(body: &'a Sender<io::Result<Bytes>>) -> Self {
        let waiting = Waiting::default();
        let writer = ZipWriter::new_stream(waiting.clone());
        Self { writer, waiting, body, missing: Vec::new() }
    }

    async fn add(
        &mut self,
        path: &str,
        options: FullFileOptions<'_, '_>,
        bytes: i64,
        mut file: impl AsyncRead + Unpin,
    ) -> Result<()> {
        self.writer.start_file(path, options)?;
        let mut piece = Vec::with_capacity(PIECE.min(bytes.try_into().unwrap_or(PIECE)));
        let mut read = 0;
        while file.read_buf(&mut piece).await? > 0 {
            self.writer.write_all(&piece)?;
            read += piece.len();
            piece.clear();
            self.send(PIECE).await?;
        }
        if i64::try_from(read)? == bytes {
            Ok(())
        } else {
            Err(format!("{path} is shorter").into())
        }
    }

    /// Sends what is waiting if it is so much. While a slow download still has enough, this waits.
    async fn send(&self, from: usize) -> Result<()> {
        let bytes = {
            let mut waiting = self.waiting.0.lock().unwrap_or_else(PoisonError::into_inner);
            if waiting.len() < from { Vec::new() } else { mem::take(&mut *waiting) }
        };
        if !bytes.is_empty() {
            self.body.send(Ok(bytes.into())).await?;
        }
        Ok(())
    }

    async fn finish(mut self) -> Result<()> {
        if !self.missing.is_empty() {
            self.writer.start_file("Not in this zip.txt", SimpleFileOptions::default())?;
            self.writer.write_all((self.missing.join("\n") + "\n").as_bytes())?;
        }
        // The writer only ends when somebody takes it.
        let writer = mem::replace(&mut self.writer, ZipWriter::new_stream(Waiting::default()));
        writer.finish()?;
        self.send(0).await
    }
}
