//! Documents that no browser can show by itself. The helper makes something out of them that it can.

use axkit::axum::extract::FromRequestParts;
use axkit::axum::http::request::Parts;
use axkit::axum::http::{HeaderValue, header};
use axkit::axum::response::Response;
use axkit::prelude::*;
use percent_encoding::percent_decode;
use raff_core::cache::Size;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::files::{self, Stored};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{gone, need};
use crate::films::Player;
use crate::made::locked;
use crate::pictures::Version;
use crate::scanning::Scanning;
use crate::trash::KeepDays;
use crate::turns::{Somebody, Turn, Work};

/// So many megabytes it takes to lay out a long document.
const PAGES: u32 = 800;
/// So many megabytes a big table needs. Excel keeps every text that comes twice in one list.
const TABLE: u32 = 400;
/// So many lines a phone gets.
const SHORT: u32 = 20_000;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Sheet {
    /// Which one, from 0 on.
    #[serde(default)]
    pub sheet: u32,
    /// Only the first 20,000 lines. A phone has no room for more.
    #[serde(default)]
    pub short: bool,
}

/// What opens a file that is locked. It is in a header, because addresses are written into logs.
/// A header knows only English letters, so the others are written as in an address: `%C3%B6`.
pub struct Password(Option<String>);

/// So long is no password that somebody types.
const LONGEST: usize = 1000;

impl<S: Send + Sync> FromRequestParts<S> for Password {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        let Some(password) = parts.headers.get("raff-password") else { return Ok(Self(None)) };
        let password = percent_decode(password.as_bytes()).decode_utf8();
        let password = password.ok().filter(|it| it.len() <= LONGEST && !it.contains('\0'));
        Ok(Self(Some(password.ok_or_else(locked)?.into_owned())))
    }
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
    /// The file has more. These are the first 200,000 lines, or fewer if they are long or somebody
    /// wanted a short one.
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

/// What is in a table: Excel, OpenDocument or CSV. Numbers look as the file says. If the file is locked
/// and the password is missing or wrong, the answer is 423.
#[get(
    "/api/files/{id}/table",
    timeout = none,
    params(("id" = Uuid, Path), Version, Sheet, ("Raff-Password" = Option<String>, Header)),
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
    which: (Query<Version>, Query<Sheet>),
    password: Password,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let (Query(Version { version }), Query(sheet)) = which;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, Some(version), days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.table((person, None), &content, sheet, password).await
}

/// A letter or slides as a PDF: Word and PowerPoint, also from before 2007, LibreOffice and RTF. It is
/// made when somebody asks for it the first time. If the file is locked and the password is missing or
/// wrong, the answer is 423.
#[get(
    "/api/files/{id}/pdf",
    timeout = none,
    params(("id" = Uuid, Path), Version, ("Raff-Password" = Option<String>, Header)),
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
    password: Password,
) -> ApiResult<Response> {
    let (State(scanning), State(KeepDays(days))) = settings;
    let person = me.session.person;
    need(&db, &me, id, Level::View).await?;
    let content = files::content(&db, person, id, Some(version), days).await?.ok_or_else(gone)?;
    scanning.may_open(&content)?;
    player.pdf((person, None), &content, password).await
}

impl Player {
    /// The memory comes last. Whoever waits for a processor would only keep it from the films.
    async fn document(&self, memory: u32) -> ApiResult<Vec<Turn>> {
        let processor = self.turns.processor(Work::Document).await?;
        Ok(vec![processor, self.turns.memory(memory).await?])
    }

    pub async fn table(
        &self,
        who: Somebody,
        stored: &Stored,
        Sheet { sheet, short }: Sheet,
        Password(password): Password,
    ) -> ApiResult<Response> {
        let size = if short { Size::ShortTable } else { Size::Table };
        // Nearly everybody only looks at the first one. And what is kept needs no password.
        let is_first = sheet == 0;
        if is_first && let Some(table) = self.made(stored, size).await? {
            return Ok(table);
        }
        let helper = self.looking.helper().ok_or_else(gone)?;
        let one = self.turns.one_more(who).await?;
        let others = self.document(TABLE).await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let part = (sheet, if short { SHORT } else { u32::MAX });
        let is_secret = password.is_some();
        let is_kept = is_first && !is_secret;
        let table = async move { helper.table(file, TABLE, part, password.as_deref()).await };
        let table = self.make(stored, (size, is_kept), (one, others), table).await?;
        Ok(if is_secret { forgotten(table) } else { table })
    }

    pub async fn pdf(
        &self,
        who: Somebody,
        stored: &Stored,
        Password(password): Password,
    ) -> ApiResult<Response> {
        if let Some(pdf) = self.made(stored, Size::Pages).await? {
            return Ok(pdf);
        }
        let helper = self.looking.helper().ok_or_else(gone)?;
        let one = self.turns.one_more(who).await?;
        let others = self.document(PAGES).await?;
        let (position, bytes) = (stored.position.cast_unsigned(), stored.bytes.cast_unsigned());
        let file = self.disk.alone(&stored.path, position, bytes).await?;
        let is_kept = password.is_none();
        let pdf = async move { helper.pdf(file, PAGES, password.as_deref()).await };
        let pdf = self.make(stored, (Size::Pages, is_kept), (one, others), pdf).await?;
        Ok(if is_kept { pdf } else { forgotten(pdf) })
    }
}

/// Neither we nor the browser keep what was behind a password.
fn forgotten(mut answer: Response) -> Response {
    answer.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer
}
