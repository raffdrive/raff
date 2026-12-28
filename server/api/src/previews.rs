//! Documents that no browser can show by itself. The helper makes something out of them that it can.

use axkit::axum::http::header;
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use raff_core::cache::Size;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::films::Player;
use crate::pictures::{Version, kept};
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::Somebody;

/// So many megabytes it takes to lay out a long document.
const PAGES: u32 = 800;
/// So many megabytes a big table needs. Excel keeps every text that comes twice in one list.
const TABLE: u32 = 400;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Sheet {
    /// Which one, from 0 on.
    #[serde(default)]
    pub sheet: u32,
    /// Only so many lines. A phone has no room for more.
    pub most: Option<u32>,
}

/// One sheet of a table, as text.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    /// The names of all sheets. A file without sheets has none.
    sheets: Vec<String>,
    /// Which of them this is.
    sheet: u32,
    columns: Vec<TableColumn>,
    /// The first line says what is in each column.
    has_head: bool,
    /// Every line ends with its last value, and the table with its last line that has one.
    rows: Vec<Vec<String>>,
    /// The file has more. These are the first 200,000 lines, or as many as were wanted, or fewer long
    /// ones.
    is_cut: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TableColumn {
    /// The letters of its longest value.
    width: u32,
    /// Most of it are numbers.
    is_number: bool,
}

/// What is in a table: Excel, OpenDocument or CSV. Numbers look as the file says.
#[get(
    "/api/files/{id}/table",
    params(("id" = Uuid, Path), Version, Sheet),
    responses(
        (status = 200, body = Table),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn read_table(
    State(db): State<Db>,
    State(player): State<Player>,
    settings: (State<Scanning>, State<KeepDays>),
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(Version { version }): Query<Version>,
    Query(sheet): Query<Sheet>,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, Some(version), days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.table((person, None), &content, sheet).await
}

/// A letter or slides as a PDF: Word and PowerPoint, also from before 2007. It is made when somebody
/// asks for it the first time.
#[get(
    "/api/files/{id}/pdf",
    timeout = none,
    params(("id" = Uuid, Path), Version),
    responses(
        (status = 200, content_type = "application/pdf", body = Vec<u8>),
        (status = "4XX", body = ApiError),
        (status = "5XX", body = ApiError),
    )
)]
async fn as_pdf(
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
    player.pdf((person, None), &content).await
}

impl Player {
    pub async fn table(&self, who: Somebody, stored: &Stored, sheet: Sheet) -> ApiResult<Response> {
        let cannot = || ApiError::not_found("This file is not a table that can be shown.");
        let helper = self.looking.helper().ok_or_else(cannot)?;
        let _turns = (self.turns.one_more(who).await?, self.turns.memory(TABLE).await?);
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let table = helper
            .table(file, TABLE, sheet.sheet, sheet.most.unwrap_or(u32::MAX))
            .await?
            .ok_or_else(cannot)?;
        let headers = [
            (header::CONTENT_TYPE, "application/json"),
            (header::CONTENT_ENCODING, "gzip"),
            // A version never changes. Whoever logs in here next has to ask again.
            (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
            (header::VARY, "cookie"),
        ];
        Ok((headers, table).into_response())
    }

    pub async fn pdf(&self, who: Somebody, stored: &Stored) -> ApiResult<Response> {
        let cannot = || ApiError::not_found("This file cannot be shown.");
        let cache = &self.looking.cache;
        if let Some(pdf) = cache.picture(&stored.hash, Size::Pages).await? {
            return Ok(kept("application/pdf", pdf));
        }
        let helper = self.looking.helper().ok_or_else(cannot)?;
        let turns = (self.turns.one_more(who).await?, self.turns.memory(PAGES).await?);
        let works = self.turns.processor().await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let (cache, hash) = (cache.clone(), stored.hash.clone());
        // On its own: whoever closes it after a moment still has it the next time.
        let pdf = tokio::spawn(async move {
            let _until_the_end = (turns, works);
            let pdf = helper.pdf(file, PAGES).await?.ok_or_else(cannot)?;
            if cache.has_room()? {
                cache.save(&hash, Size::Pages, pdf.clone()).await?;
            }
            Ok::<_, ApiError>(pdf)
        });
        Ok(kept("application/pdf", pdf.await.map_err(ApiError::internal)??))
    }
}
