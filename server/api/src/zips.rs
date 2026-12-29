//! Several files or whole folders in one zip. It is written while it is sent, so it starts at once
//! and never needs much memory, however big it gets.

use std::collections::HashSet;
use std::error::Error;
use std::io;

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::header;
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use futures_util::stream;
use raff_core::disk::Disk;
use raff_core::name;
use raff_core::zip::Zip;
use raff_db::Db;
use raff_db::files::{self, After, Item, Stored};
use raff_db::lists::{self, Found};
use serde::Deserialize;
use time::OffsetDateTime;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc::{self, Sender};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::downloads::attachment;
use crate::files::gone;
use crate::languages::{self, translated};
use crate::scanning::Scanning;

/// These are read from the disk and sent at once.
const PIECE: usize = 128 * 1024;
/// So many lines of a folder at once.
const SOME: i64 = 1000;
/// So many missing files are named, and the others only counted.
const MISSING: usize = 1000;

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
        let (body, pieces) = mpsc::channel(1);
        tokio::spawn(languages::kept_for(async move {
            // If something goes wrong, the download must not look as if it were complete.
            if let Err(error) = self.pack(found, &body).await
                && !body.is_closed()
            {
                tracing::error!(error, "a zip broke off");
                drop(body.send(Err(io::Error::other(error))).await);
            }
        }));
        let pieces =
            stream::unfold(pieces, async |mut pieces| Some((pieces.recv().await?, pieces)));
        let kind = [(header::CONTENT_TYPE, "application/zip")];
        Ok((attachment(&name), kind, Body::from_stream(pieces)).into_response())
    }

    async fn pack(&self, found: Vec<Found>, body: &Sender<Piece>) -> Result<()> {
        // Two files from different folders can have the same name, but not in one zip.
        let mut names = HashSet::new();
        let items = found.into_iter().map(|Found { mut item, .. }| {
            let mut number = 2;
            let name = item.name.clone();
            while !names.insert(item.name.clone()) {
                item.name = name::numbered(&name, number);
                number += 1;
            }
            item
        });
        let zip = Zip::new(self.disk.scratch().await?);
        let mut download = Download { zip, body, missing: Vec::new(), more_missing: 0 };
        self.add("", items.collect(), &mut download).await?;
        download.finish().await
    }

    /// Everything in a folder.
    async fn add_folder(&self, id: Uuid, path: &str, download: &mut Download<'_>) -> Result<()> {
        let mut after = After::default();
        loop {
            let items = files::list(&self.db, Uuid::nil(), id, &after, SOME).await?;
            let Some(last) = items.last() else { return Ok(()) };
            after = last.into();
            self.add(path, items, download).await?;
        }
    }

    /// The folders with everything in them, and then the files.
    async fn add(&self, at: &str, items: Vec<Item>, download: &mut Download<'_>) -> Result<()> {
        // Windows would take a "\" for the end of a folder, and could write somewhere else.
        let path = |item: &Item| format!("{at}{}", item.name.replace('\\', "%5C"));
        let (folders, files): (Vec<_>, Vec<_>) = items.into_iter().partition(|it| it.is_folder);
        for folder in folders {
            let path = path(&folder) + "/";
            download.add(path.clone(), folder.changed_at, 0, tokio::io::empty()).await?;
            Box::pin(self.add_folder(folder.id, &path, download)).await?;
        }
        let ids: Vec<_> = files.iter().map(|it| it.id).collect();
        let mut contents = files::contents(&self.db, self.person, &ids).await?;
        for file in files {
            let Some(content) = contents.remove(&file.id) else { continue };
            let bytes = content.bytes.cast_unsigned();
            match self.open(&content).await {
                Ok(from) => download.add(path(&file), file.changed_at, bytes, from).await?,
                Err(_) if download.missing.len() == MISSING => download.more_missing += 1,
                Err(why) => download.missing.push(format!("{}: {}", path(&file), translated(why))),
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

type Piece = io::Result<Bytes>;

/// Sends the zip in pieces. While a slow download still has enough, everything here waits.
struct Download<'a> {
    zip: Zip,
    body: &'a Sender<Piece>,
    /// What is not in it, and why.
    missing: Vec<String>,
    more_missing: usize,
}

impl Download<'_> {
    async fn add(
        &mut self,
        path: String,
        changed_at: OffsetDateTime,
        bytes: u64,
        mut from: impl AsyncRead + Unpin,
    ) -> Result<()> {
        let mut entry = self.zip.begin(path, changed_at, bytes)?;
        let mut piece = Vec::with_capacity(PIECE.min(bytes.try_into().unwrap_or(PIECE)));
        while bytes > 0 && from.read_buf(&mut piece).await? > 0 {
            self.zip.write(&mut entry, &piece);
            piece.clear();
            self.send().await?;
        }
        self.zip.end(entry).await?;
        // Folders and empty files are something too, if there are many of them.
        self.send().await
    }

    async fn send(&mut self) -> Result<()> {
        if let Some(bytes) = self.zip.take(PIECE) {
            self.body.send(Ok(bytes.into())).await?;
        }
        Ok(())
    }

    async fn finish(mut self) -> Result<()> {
        if !self.missing.is_empty() {
            if self.more_missing > 0 {
                let count = self.more_missing;
                self.missing.push(translated(format!("And {count} more.")));
            }
            let text = self.missing.join("\n") + "\n";
            let (name, now) = (translated("Not in this zip".to_owned()), OffsetDateTime::now_utc());
            self.add(name + ".txt", now, text.len() as u64, text.as_bytes()).await?;
        }
        let mut rest = self.zip.finish().await?;
        loop {
            let mut piece = Vec::with_capacity(PIECE);
            if rest.read_buf(&mut piece).await? == 0 {
                return Ok(());
            }
            self.body.send(Ok(piece.into())).await?;
        }
    }
}
