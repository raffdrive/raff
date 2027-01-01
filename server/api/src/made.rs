//! What the helper makes out of a file when somebody asks for it the first time: a PDF, a table as
//! text, moments of a film. After that it is in the cache.

use std::io;

use axkit::axum::body::{Body, Bytes};
use axkit::axum::http::{HeaderValue, StatusCode, header};
use axkit::axum::response::Response;
use axkit::prelude::*;
use futures_util::stream;
use raff_core::cache::Size;
use raff_core::helper::Nothing;
use raff_db::files::Stored;
use tokio_util::io::ReaderStream;

use crate::films::Player;
use crate::pictures::kept;
use crate::turns::Turn;

const PIECE: usize = 128 * 1024;

impl Player {
    /// What was made before. Nothing if nobody asked for it yet, and an error if it cannot be made.
    pub async fn made(&self, stored: &Stored, size: Size) -> ApiResult<Option<Response>> {
        let cache = &self.looking.cache;
        if cache.is_hopeless(&stored.hash, size) {
            return Err(cannot());
        }
        let Some((file, bytes)) = cache.open(&stored.hash, size).await? else { return Ok(None) };
        let pieces = ReaderStream::with_capacity(tokio::fs::File::from_std(file), PIECE);
        Ok(Some(answer(size, bytes, Body::from_stream(pieces))))
    }

    /// Not everything is worth keeping. Then it is only sent.
    pub async fn make(
        &self,
        stored: &Stored,
        (size, is_kept): (Size, bool),
        (one, others): (Turn, Vec<Turn>),
        work: impl Future<Output = io::Result<Result<Vec<u8>, Nothing>>> + Send + 'static,
    ) -> ApiResult<Response> {
        let (cache, disk) = (self.looking.cache.clone(), self.disk.clone());
        let (hash, path) = (stored.hash.clone(), stored.path.clone());
        // On its own: whoever closes it after a moment still has it the next time. It counts as theirs
        // until it is done, or somebody could start any number by closing them at once.
        let made = tokio::spawn(async move {
            let _until_the_end = others;
            let made = work.await?.map(Bytes::from);
            match &made {
                Err(Nothing::Cannot) if is_kept => cache.give_up(&hash, size),
                Ok(made) if is_kept && cache.has_room()? => {
                    cache.save(&hash, size, made.clone()).await?;
                    // Somebody deleted the file meanwhile, and nothing of it may stay.
                    if !disk.has(&path) {
                        cache.remove(&hash).await?;
                    }
                }
                _ => {}
            }
            Ok::<_, io::Error>((made, one))
        });
        let (made, one) = made.await.map_err(ApiError::internal)??;
        let made = made.map_err(|why| match why {
            Nothing::Locked => locked(),
            Nothing::Cannot => cannot(),
        })?;
        let bytes = made.len() as u64;
        // It is in memory until the last piece is on its way, so their turn lasts as long.
        let pieces = stream::unfold((made, one), async |(mut left, one)| {
            let piece = left.split_to(left.len().min(PIECE));
            (!piece.is_empty()).then_some((Ok::<_, io::Error>(piece), (left, one)))
        });
        Ok(answer(size, bytes, Body::from_stream(pieces)))
    }
}

fn answer(size: Size, bytes: u64, body: Body) -> Response {
    let (kind, is_packed) = match size {
        Size::Pages => ("application/pdf", false),
        Size::Table | Size::ShortTable => ("application/json", true),
        Size::Small | Size::Large | Size::Scenes => ("image/webp", false),
    };
    let mut answer = kept(kind, body);
    let headers = answer.headers_mut();
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes));
    if is_packed {
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    answer
}

pub fn locked() -> ApiError {
    ApiError::new(StatusCode::LOCKED, "This file is locked with a password.")
}

fn cannot() -> ApiError {
    ApiError::not_found("This file cannot be shown.")
}
