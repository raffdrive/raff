//! Small pictures of photos, films and PDFs.

use axkit::axum::http::header;
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use raff_core::cache::Size;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::{files, looking};
use serde::Deserialize;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::visitors::Visitor;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Which {
    /// The one for the whole screen, and not the one for a list.
    #[serde(default)]
    large: bool,
    /// Which version of the file. A version never changes, so the browser keeps its picture and
    /// never asks again.
    version: Uuid,
}

/// A picture of what is in a file, as WebP. An item says whether there is one.
#[get(
    "/api/files/{id}/picture",
    responses(
        (status = 200, content_type = "image/webp", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn picture(
    State(db): State<Db>,
    settings: (State<Scanning>, State<KeepDays>, State<Looking>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(which): Query<Which>,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days)), State(looking)) = settings;
    need(&db, &me, id, Level::View).await?;
    send(&db, &looking, &scanning, (id, me.session.person, days), &which).await
}

/// The same for a file that a public link opens.
#[get(
    "/api/links/{link}/files/{id}/picture",
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Which),
    responses(
        (status = 200, content_type = "image/webp", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_picture(
    State(db): State<Db>,
    State(looking): State<Looking>,
    State(scanning): State<Scanning>,
    visitor: Visitor,
    Query(which): Query<Which>,
) -> ApiResult<Response> {
    let file = visitor.asked(&db).await?;
    send(&db, &looking, &scanning, (file.id, Uuid::nil(), 0), &which).await
}

/// Older versions only for as many days as they are kept.
async fn send(
    db: &Db,
    looking: &Looking,
    scanning: &Scanning,
    (id, person, days): (Uuid, Uuid, i32),
    which: &Which,
) -> ApiResult<Response> {
    let content = files::content(db, person, id, Some(which.version), days).await?;
    let content = content.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    let size = if which.large { Size::Large } else { Size::Small };
    let Some(webp) = looking.cache.picture(&content.hash, size).await? else {
        looking::picture_again(db, content.id, which.large).await?; // somebody emptied the folder
        return Err(gone());
    };
    let headers = [
        (header::CONTENT_TYPE, "image/webp"),
        (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
        // Whoever logs in to this browser next has to ask for them again. Emptying its cache at the
        // logout would do that too, but it can take minutes, and nobody can log out meanwhile.
        (header::VARY, "cookie"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'"),
    ];
    Ok((headers, webp).into_response())
}
