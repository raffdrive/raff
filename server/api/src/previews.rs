//! Documents that no browser can show by itself. The helper makes something out of them that it can.

use axkit::axum::http::header;
use axkit::axum::response::{IntoResponse, Response};
use axkit::prelude::*;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::films::Player;
use crate::pictures::Version;
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::Somebody;

/// So many megabytes a big table needs. Excel keeps every text that comes twice in one list.
const TABLE: u32 = 400;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Sheet {
    /// Which one, from 0 on.
    #[serde(default)]
    pub sheet: u32,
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
    /// The file has more. These are the first 200,000 lines, or fewer long ones.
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
    Query(Sheet { sheet }): Query<Sheet>,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, Some(version), days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.table((person, None), &content, sheet).await
}

impl Player {
    pub async fn table(&self, who: Somebody, stored: &Stored, sheet: u32) -> ApiResult<Response> {
        let cannot = || ApiError::not_found("This file is not a table that can be shown.");
        let helper = self.looking.helper().ok_or_else(cannot)?;
        let _turns = (self.turns.one_more(who).await?, self.turns.memory(TABLE).await?);
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let table = helper.table(file, TABLE, sheet).await?.ok_or_else(cannot)?;
        let headers = [
            (header::CONTENT_TYPE, "application/json"),
            (header::CONTENT_ENCODING, "gzip"),
            // A version never changes. Whoever logs in here next has to ask again.
            (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
            (header::VARY, "cookie"),
        ];
        Ok((headers, table).into_response())
    }
}
