//! What somebody without an account can do with a public link: look and download, nothing else.

use axkit::axum::extract::{FromRequestParts, RawPathParams};
use axkit::axum::http::{HeaderMap, request::Parts};
use axkit::axum::response::Response;
use axkit::prelude::*;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use raff_core::disk::Disk;
use raff_core::vault::Vault;
use raff_core::{key, password};
use raff_db::Db;
use raff_db::actions::{self, What, Who};
use raff_db::files::{self, Item, Node, Stored};
use raff_db::links::{self, Working};
use raff_db::lists;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::Client;
use crate::downloads::{Which, send};
use crate::files::{Listing, Part, listing};
use crate::films::{Moment, Player};
use crate::inside::{SeveralInside, Where, ZipFolder};
use crate::limits::{Limits, network};
use crate::login::busy;
use crate::pictures::Version;
use crate::previews::{Password, Sheet, Table};
use crate::scanning::Scanning;
use crate::turns::Somebody;
use crate::zips::{Packer, Several};

/// The port for public links has these and no others.
pub const ROUTES: &[&str] = &[
    "/api/links/open",
    "/api/links/{link}/zip",
    "/api/links/{link}/folders/{id}",
    "/api/links/{link}/files/{id}/content",
    "/api/links/{link}/files/{id}/picture",
    "/api/links/{link}/files/{id}/pdf",
    "/api/links/{link}/files/{id}/table",
    "/api/links/{link}/files/{id}/film",
    "/api/links/{link}/files/{id}/scenes",
    "/api/links/{link}/files/{id}/inside",
    "/api/links/{link}/files/{id}/inside/zip",
    "/api/links/{link}/files/{id}/inside/files/{entry}/content",
];

/// The same answer for a wrong key, a link that was removed, and one that is over.
fn gone() -> ApiError {
    ApiError::not_found("This link does not work any more. Ask whoever sent it for a new one.")
}

/// A stranger who opened a link with its key, and with its password if it has one. The key itself
/// comes only once, so it is in no address and in no log.
pub(crate) struct Visitor {
    /// `{link}` in the address.
    link: Working,
    /// `{id}` in the address: which file or folder they ask for. Without it: what the link opens.
    asked: Uuid,
}

impl Visitor {
    fn cookie(client: &Client, link: Uuid) -> String {
        let safe = if client.https { "__Host-" } else { "" };
        format!("{safe}raff-link-{link}")
    }

    /// What the cookie proves: this link, with the password that it has right now.
    fn proof(link: &Working) -> String {
        format!("{:?}", link.password_hash.as_deref().map(key::fingerprint))
    }

    fn is_let_in(vault: &Vault, jar: &CookieJar, client: &Client, link: &Working) -> bool {
        let cookie = jar.get(&Self::cookie(client, link.id));
        let locked = cookie.and_then(|it| BASE64_URL_SAFE_NO_PAD.decode(it.value()).ok());
        let proof = locked.and_then(|locked| vault.unlock(&format!("visit {}", link.id), &locked));
        proof.is_some_and(|proof| proof == Self::proof(link))
    }

    fn let_in(vault: &Vault, client: &Client, link: &Working) -> ApiResult<Cookie<'static>> {
        let proof = vault.lock(&format!("visit {}", link.id), &Self::proof(link));
        let proof = proof.ok_or_else(|| ApiError::internal("cannot lock a cookie"))?;
        let cookie = (Self::cookie(client, link.id), BASE64_URL_SAFE_NO_PAD.encode(proof));
        let cookie = Cookie::build(cookie).path("/").http_only(true).secure(client.https);
        let cookie = cookie.same_site(SameSite::Lax).max_age(time::Duration::DAY);
        Ok(cookie.build())
    }

    /// Only what the link opens, and what is in it.
    pub(crate) async fn asked(&self, db: &Db) -> ApiResult<Node> {
        files::find_inside(db, self.link.item, self.asked).await?.ok_or_else(gone)
    }

    /// What they ask for, for the helper.
    async fn opened(
        &self,
        db: &Db,
        scanning: &Scanning,
        client: &Client,
        version: Option<Uuid>,
    ) -> ApiResult<(Somebody, Node, Stored)> {
        let file = self.asked(db).await?;
        let content = files::content(db, Uuid::nil(), file.id, version, 0).await?;
        let content = content.ok_or_else(gone)?;
        scanning.may_open(&content)?;
        Ok(((self.link.id, Some(network(client.ip))), file, content))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Visitor {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> ApiResult<Self> {
        let State(db) = State::<Db>::from_request_parts(parts, state).await?;
        let State(vault) = State::<Vault>::from_request_parts(parts, state).await?;
        let client = Client::from_request_parts(parts, state).await?;
        let jar = CookieJar::from_headers(&parts.headers);
        let params = RawPathParams::from_request_parts(parts, state).await.map_err(|_| gone())?;
        let param = |wanted| params.iter().find(|(name, _)| *name == wanted)?.1.parse().ok();
        let id = param("link").ok_or_else(gone)?;
        let link = links::working(&db, None, Some(id)).await?;
        let link = link.filter(|link| Self::is_let_in(&vault, &jar, &client, link));
        let link = link.ok_or_else(gone)?;
        Ok(Self { asked: param("id").unwrap_or(link.item), link })
    }
}

/// Names of people and what else is shared are not for strangers.
fn without_names(item: Item) -> Item {
    Item {
        changed_by: None,
        shared_with: 0,
        has_link: false,
        is_starred: false,
        tags: vec![],
        ..item
    }
}

#[derive(Deserialize, ToSchema)]
struct OpenLink {
    /// What comes after the `#` in the link.
    key: String,
    password: Option<String>,
}

#[derive(Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct OpenedLink {
    /// Ask again, with the password. Everything else is empty.
    needs_password: bool,
    /// For the other addresses.
    id: Option<Uuid>,
    /// What it opens.
    item: Option<Item>,
    /// The name of who made the link.
    created_by: Option<String>,
    /// A new file is checked for viruses. Until then it does not open.
    scans_files: bool,
}

/// Opens a public link. After that, this browser can use the addresses below for one day.
#[post("/api/links/open", ok = OpenedLink)]
async fn open_link(
    State(db): State<Db>,
    State(vault): State<Vault>,
    State(limits): State<Limits>,
    State(scanning): State<Scanning>,
    client: Client,
    jar: CookieJar,
    Json(open): Json<OpenLink>,
) -> ApiResult<(CookieJar, Json<OpenedLink>)> {
    limits.one_more_visit(client.ip)?;
    let key = key::fingerprint(&open.key);
    let link = links::working(&db, Some(&key), None).await?.ok_or_else(gone)?;
    let mut jar = jar;
    if !Visitor::is_let_in(&vault, &jar, &client, &link) {
        if let Some(hash) = &link.password_hash {
            let Some(password) = open.password else {
                return Ok((jar, Json(OpenedLink { needs_password: true, ..Default::default() })));
            };
            limits.one_more_try(client.ip, &format!("link {}", link.id))?;
            let is_right = password::is_right(password, Some(hash.clone())).await;
            if !is_right.ok_or_else(busy)? {
                return Err(ApiError::forbidden("This password is wrong."));
            }
        }
        jar = jar.add(Visitor::let_in(&vault, &client, &link)?);
        let node = files::find_inside(&db, link.item, link.item).await?.ok_or_else(gone)?;
        let who = Who { ip: Some(client.ip), ..Who::default() };
        let detail = json!({ "name": node.name });
        actions::add_about(&db, who, What::LinkOpened, &node, detail).await?;
        links::opened(&db, link.id).await?;
    }
    let item = lists::some(&db, link.person, &[link.item]).await?.pop().ok_or_else(gone)?;
    let opened = OpenedLink {
        needs_password: false,
        id: Some(link.id),
        item: Some(without_names(item.item)),
        created_by: Some(link.created_by),
        scans_files: scanning.scanner.is_some(),
    };
    Ok((jar, Json(opened)))
}

/// What is in a folder that a public link opens.
#[get("/api/links/{link}/folders/{id}", params(("link" = Uuid, Path), ("id" = Uuid, Path), Part))]
async fn visit_folder(
    State(db): State<Db>,
    visitor: Visitor,
    Query(part): Query<Part>,
) -> ApiResult<Json<Listing>> {
    let folder = visitor.asked(&db).await?;
    folder.is_folder.then_some(()).ok_or_else(gone)?;
    let way = files::way_inside(&db, visitor.link.item, folder.id).await?;
    let mut listing = listing(&db, Uuid::nil(), &folder, way, &part).await?;
    listing.items = listing.items.into_iter().map(without_names).collect();
    Ok(Json(listing))
}

/// Downloads several files and folders that a public link opens as one zip. See `/api/zip`.
#[post(
    "/api/links/{link}/zip",
    params(("link" = Uuid, Path)),
    request_body(content = Several, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, content_type = "application/zip", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_zip(
    State(db): State<Db>,
    State(disk): State<Disk>,
    State(scanning): State<Scanning>,
    State(limits): State<Limits>,
    client: Client,
    visitor: Visitor,
    Form(several): Form<Several>,
) -> ApiResult<Response> {
    limits.one_more_visit(client.ip)?;
    let items = files::only_inside(&db, visitor.link.item, &several.item).await?;
    let found = lists::some(&db, visitor.link.person, &items).await?;
    Packer { db, disk, scanning, person: Uuid::nil() }.send(found)
}

/// A sheet of a table that a public link opens. See `/api/files/{id}/table`.
#[get(
    "/api/links/{link}/files/{id}/table",
    timeout = none,
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Version, Sheet, ("Raff-Password" = Option<String>, Header)),
    responses(
        (status = 200, body = Table),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_table(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<Limits>),
    client: Client,
    visitor: Visitor,
    which: (Query<Version>, Query<Sheet>),
    password: Password,
) -> ApiResult<Response> {
    let (State(scanning), State(limits)) = settings;
    let (Query(Version { version }), Query(sheet)) = which;
    limits.one_more_visit(client.ip)?;
    let (who, _, content) = visitor.opened(&db, &scanning, &client, Some(version)).await?;
    player.table(who, &content, sheet, password).await
}

/// A document that a public link opens, as a PDF. See `/api/files/{id}/pdf`.
#[get(
    "/api/links/{link}/files/{id}/pdf",
    timeout = none,
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Version, ("Raff-Password" = Option<String>, Header)),
    responses(
        (status = 200, content_type = "application/pdf", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_pdf(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<Limits>),
    client: Client,
    visitor: Visitor,
    Query(Version { version }): Query<Version>,
    password: Password,
) -> ApiResult<Response> {
    let (State(scanning), State(limits)) = settings;
    limits.one_more_visit(client.ip)?;
    let (who, _, content) = visitor.opened(&db, &scanning, &client, Some(version)).await?;
    player.pdf(who, &content, password).await
}

/// Downloads a file that a public link opens. See `/api/files/{id}/content`.
#[get(
    "/api/links/{link}/files/{id}/content",
    params(("link" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, content_type = "*/*", body = Vec<u8>),
        (status = 206, content_type = "*/*", body = Vec<u8>),
        (status = 304, description = "Nothing changed since the last time"),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_file(
    State(db): State<Db>,
    State(disk): State<Disk>,
    State(scanning): State<Scanning>,
    visitor: Visitor,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let file = visitor.asked(&db).await?;
    let content = files::content(&db, Uuid::nil(), file.id, None, 0).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    send(&disk, &file.name, &content, &headers).await
}

/// Plays a film or a song that a public link opens. See `/api/files/{id}/film`.
#[get(
    "/api/links/{link}/files/{id}/film",
    timeout = none,
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Moment),
    responses(
        (status = 200, content_type = "video/mp4", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_film(
    State(db): State<Db>,
    State(player): State<Player>,
    State(scanning): State<Scanning>,
    State(limits): State<Limits>,
    client: Client,
    visitor: Visitor,
    Query(moment): Query<Moment>,
) -> ApiResult<Response> {
    limits.one_more_visit(client.ip)?;
    let (who, file, content) = visitor.opened(&db, &scanning, &client, None).await?;
    player.play(who, &file.name, &content, &moment).await
}

/// Moments of a film that a public link opens. See `/api/files/{id}/scenes`.
#[get(
    "/api/links/{link}/files/{id}/scenes",
    timeout = none,
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Version),
    responses(
        (status = 200, content_type = "image/webp", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_scenes(
    State(db): State<Db>,
    State(player): State<Player>,
    State(scanning): State<Scanning>,
    State(limits): State<Limits>,
    client: Client,
    visitor: Visitor,
    Query(Version { version }): Query<Version>,
) -> ApiResult<Response> {
    limits.one_more_visit(client.ip)?;
    let (who, _, content) = visitor.opened(&db, &scanning, &client, Some(version)).await?;
    player.scenes(who, &content).await
}

/// What is in a zip that a public link opens. See `/api/files/{id}/inside`.
#[get(
    "/api/links/{link}/files/{id}/inside",
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Where)
)]
async fn visit_inside(
    State(db): State<Db>,
    State(player): State<Player>,
    State(scanning): State<Scanning>,
    State(limits): State<Limits>,
    client: Client,
    visitor: Visitor,
    Query(place): Query<Where>,
) -> ApiResult<Json<ZipFolder>> {
    limits.one_more_visit(client.ip)?;
    let (who, file, content) = visitor.opened(&db, &scanning, &client, None).await?;
    let zip = lists::some(&db, visitor.link.person, &[file.id]).await?.pop().ok_or_else(gone)?;
    let way = match file.parent {
        Some(folder) if file.id != visitor.link.item => {
            files::way_inside(&db, visitor.link.item, folder).await?
        }
        _ => vec![],
    };
    let lines = player.inside(who, &content, &place).await?;
    Ok(Json(ZipFolder { zip: without_names(zip.item), way, may_unpack: false, lines }))
}

/// Downloads one file out of a zip that a public link opens.
#[get(
    "/api/links/{link}/files/{id}/inside/files/{entry}/content",
    timeout = none,
    params(("link" = Uuid, Path), ("id" = Uuid, Path), ("entry" = String, Path), Which),
    responses(
        (status = 200, content_type = "*/*", body = Vec<u8>),
        (status = 304, description = "Nothing changed since the last time"),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_file_inside(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<Limits>, Client),
    visitor: Visitor,
    Path(way): Path<(Uuid, Uuid, String)>,
    Query(which): Query<Which>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (State(scanning), State(limits), client) = settings;
    limits.one_more_visit(client.ip)?;
    let (who, _, content) = visitor.opened(&db, &scanning, &client, which.version).await?;
    player.take_one(who, &content, &way.2, &headers).await
}

/// Downloads some files and folders out of a zip that a public link opens, as another zip.
#[post(
    "/api/links/{link}/files/{id}/inside/zip",
    timeout = none,
    params(("link" = Uuid, Path), ("id" = Uuid, Path), Which),
    request_body(content = SeveralInside, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, content_type = "application/zip", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn visit_zip_inside(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<Limits>, Client),
    visitor: Visitor,
    Query(which): Query<Which>,
    Form(several): Form<SeveralInside>,
) -> ApiResult<Response> {
    let (State(scanning), State(limits), client) = settings;
    limits.one_more_visit(client.ip)?;
    let (who, _, content) = visitor.opened(&db, &scanning, &client, which.version).await?;
    player.take_some(who, &content, &several.item).await
}
