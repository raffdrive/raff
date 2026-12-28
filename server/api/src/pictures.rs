//! Small pictures of photos, films and PDFs, and what a photo knows about itself.

use axkit::axum::http::header;
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use raff_core::cache::Size;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use raff_db::looking;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::films::Player;
use crate::looking::Looking;
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::Somebody;
use crate::visitors::Visitor;

/// So many megabytes are enough for what stands at the beginning of a photo.
const BEGINNING: u32 = 100;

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

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Version {
    pub version: Uuid,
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

/// What the camera wrote into a photo. Everything can be missing.
#[derive(Default, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct PhotoAbout {
    /// In pixels, as it is shown.
    width: Option<u32>,
    height: Option<u32>,
    /// What the clock of the camera showed, such as `2026-05-06T07:08:09`. Nobody knows its time zone.
    taken_at: Option<String>,
    camera: Option<String>,
    lens: Option<String>,
    /// The number after "f/".
    aperture: Option<f64>,
    /// In seconds.
    exposure: Option<f64>,
    iso: Option<u32>,
    /// In millimetres, as on an old camera with film.
    focal_length: Option<u32>,
    place: Option<PhotoPlace>,
}

#[derive(Deserialize, Serialize, ToSchema)]
struct PhotoPlace {
    latitude: f64,
    longitude: f64,
    /// The nearest one, if there is one at all.
    town: Option<PhotoTown>,
}

#[derive(Deserialize, Serialize, ToSchema)]
struct PhotoTown {
    name: String,
    /// The two letters of its country, such as "MY".
    country: String,
    kilometres: f64,
}

/// When a photo was taken, with what, and where.
#[get("/api/files/{id}/about")]
async fn about_photo(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PhotoAbout>> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, None, days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    let Some(helper) = player.looking.helper() else { return Ok(Json::default()) };
    let _turns =
        (player.turns.one_more((person, None)).await?, player.turns.memory(BEGINNING).await?);
    let (position, bytes) = (content.position.cast_unsigned(), content.bytes.cast_unsigned());
    let file = player.disk.alone(&content.path, position, bytes).await?;
    let about = helper.about(file, BEGINNING).await?;
    // Nothing is known about something that is no photo, and nobody needs to hear more than that.
    let about = about.and_then(|about| serde_json::from_slice(&about).ok());
    Ok(Json(about.unwrap_or_default()))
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
    Ok(kept("image/webp", webp))
}

/// 50 moments of a film on one picture, evenly spread, in rows of ten: number `n` shows the film at
/// `(n + 0.5) / 50` of its length. The first time it takes some seconds, or minutes for a big one.
#[get(
    "/api/files/{id}/scenes",
    timeout = none,
    params(("id" = Uuid, Path), Version),
    responses(
        (status = 200, content_type = "image/webp", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn film_scenes(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(Version { version }): Query<Version>,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, Some(version), days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.scenes((person, None), &content).await
}

impl Player {
    pub async fn scenes(&self, who: Somebody, stored: &Stored) -> ApiResult<Response> {
        let cache = &self.looking.cache;
        if let Some(webp) = cache.picture(&stored.hash, Size::Scenes).await? {
            return Ok(kept("image/webp", webp));
        }
        let helper = self.looking.helper().ok_or_else(gone)?;
        let one = self.turns.one_more(who).await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let film = {
            let _looks = self.turns.memory(BEGINNING).await?;
            helper.film(file.try_clone()?, BEGINNING).await?.ok_or_else(gone)?
        };
        let (cache, hash) = (cache.clone(), stored.hash.clone());
        let needs = film.megabytes;
        let memory = self.turns.memory(needs).await?;
        let works = self.turns.processor().await?;
        // On its own: whoever closes the film after a moment still has them the next time.
        let scenes = tokio::spawn(async move {
            let _until_the_end = (one, memory, works);
            let limit = needs.saturating_mul(3) / 2;
            let webp = helper.scenes(file, limit, &film).await?.ok_or_else(gone)?;
            if cache.has_room()? {
                cache.save(&hash, Size::Scenes, webp.clone()).await?;
            }
            Ok::<_, ApiError>(webp)
        });
        Ok(kept("image/webp", scenes.await.map_err(ApiError::internal)??))
    }
}

/// The browser keeps it: the address has the version in it, and a version never changes.
pub fn kept(kind: &'static str, bytes: Vec<u8>) -> Response {
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
        // Whoever logs in to this browser next has to ask for them again. Emptying its cache at the
        // logout would do that too, but it can take minutes, and nobody can log out meanwhile.
        (header::VARY, "cookie"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'"),
    ];
    (headers, bytes).into_response()
}
