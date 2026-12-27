//! A page of the website broke in the browser of somebody. They can do nothing with the reason, but
//! whoever runs Raff can: so it stands in the log of the server.

use axkit::prelude::*;
use serde::Deserialize;

use crate::device::Client;
use crate::limits::Limits;

/// Enough for a reason and where it happened. Nobody can fill the disk with it.
const MOST: usize = 4096;

#[derive(Deserialize, ToSchema)]
struct Broken {
    /// Its address, without what comes after a `?` or `#`.
    page: String,
    /// What the browser says.
    why: String,
}

/// Writes into the log of the server that a page of the website broke. Without a login too: a page
/// for logging in can break like all others.
#[post("/api/broken", body_limit = MOST)]
async fn page_broke(
    State(limits): State<Limits>,
    client: Client,
    Json(Broken { page, why }): Json<Broken>,
) -> ApiResult<StatusCode> {
    limits.one_more_report()?;
    // With "?", so that nobody can write something that looks like another line of the log.
    tracing::error!(?page, ?why, browser = ?client.user_agent, "a page of the website broke");
    Ok(StatusCode::NO_CONTENT)
}
