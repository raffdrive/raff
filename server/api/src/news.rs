//! What somebody should know without looking for it. How many are new comes with the changes.

use axkit::prelude::*;
use raff_db::Db;
use raff_db::news::{self, News, Topic};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::Part;
use crate::mail::Post;

#[derive(Serialize, ToSchema)]
struct NewsList {
    /// The newest first.
    news: Vec<News>,
    /// If there is more after these: ask for it with this as `after`.
    next: Option<String>,
}

/// The last one of a part.
#[derive(Serialize, Deserialize)]
struct Last(Uuid);

impl From<&News> for Last {
    fn from(last: &News) -> Self {
        Self(last.id)
    }
}

/// What I should know, from the last three months.
#[get("/api/news")]
async fn my_news(
    State(db): State<Db>,
    me: LoggedIn,
    Query(part): Query<Part>,
) -> ApiResult<Json<NewsList>> {
    let after = part.after::<Last>()?.map(|last| last.0);
    let (person, session) = (me.session.person, me.session.id);
    let mut news = news::list(&db, person, session, after, part.most() + 1).await?;
    let next = part.cut::<_, Last>(&mut news)?;
    Ok(Json(NewsList { news, next }))
}

#[derive(Deserialize, ToSchema)]
struct Seen {
    /// The newest one that I saw.
    last: Uuid,
}

/// I saw this one, and everything before it.
#[post("/api/news/seen")]
async fn seen(
    State(db): State<Db>,
    me: LoggedIn,
    Json(Seen { last }): Json<Seen>,
) -> ApiResult<StatusCode> {
    news::seen(&db, me.session.person, me.session.id, last).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Mails {
    /// Without a mail server nobody gets any.
    is_possible: bool,
    /// About these I get none.
    quiet: Vec<Topic>,
}

/// Which mails I get.
#[get("/api/news/mails")]
async fn my_mails(
    State(db): State<Db>,
    State(post): State<Post>,
    me: LoggedIn,
) -> ApiResult<Json<Mails>> {
    let is_possible = post.server(&db).await?.is_some();
    Ok(Json(Mails { is_possible, quiet: news::quiet(&db, me.session.person).await? }))
}

#[derive(Deserialize, ToSchema)]
struct Quiet {
    /// About these I want none.
    quiet: Vec<Topic>,
}

#[put("/api/news/mails")]
async fn choose_mails(
    State(db): State<Db>,
    me: LoggedIn,
    Json(Quiet { mut quiet }): Json<Quiet>,
) -> ApiResult<StatusCode> {
    // Whoever took over a device must not be able to hide it.
    if quiet.contains(&Topic::Logins) {
        me.must_be_confirmed()?;
    }
    quiet.dedup();
    quiet.truncate(10);
    news::set_quiet(&db, me.session.person, &quiet).await?;
    Ok(StatusCode::NO_CONTENT)
}
