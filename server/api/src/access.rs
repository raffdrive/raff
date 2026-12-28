//! Who may open a file or folder. The people of a shared drive are simply those who may open its
//! top folder.

use axkit::prelude::*;
use raff_db::access::{self, Access, Given, Level, Somebody};
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::Node;
use raff_db::{Db, PgConnection, drives, news};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::need;

/// Whoever manages it decides. For a shared drive also every admin: otherwise nobody could, after
/// the last one who managed it left.
async fn need_to_share(db: &mut PgConnection, me: &LoggedIn, id: Uuid) -> ApiResult<Node> {
    let shared = drives::shared(&mut *db, id).await?;
    match (need(db, me, id, Level::Manage).await, shared) {
        (Ok(node), None) if node.parent.is_none() => {
            let text =
                "Your own drive is only for you. Share a folder in it, or use a shared drive.";
            Err(ApiError::conflict(text))
        }
        (Err(_), Some(top)) if me.session.is_admin => Ok(top),
        (node, _) => node,
    }
}

/// The same, to change something. As an admin that is like everything else that only admins can do.
async fn need_to_change(db: &mut PgConnection, me: &LoggedIn, id: Uuid) -> ApiResult<Node> {
    let is_mine = need(&mut *db, me, id, Level::Manage).await.is_ok();
    let node = need_to_share(db, me, id).await?;
    if !is_mine {
        me.must_be_confirmed()?;
    }
    Ok(node)
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Who {
    /// Any part of a name or an email. Without it: the first ones by name.
    #[serde(default)]
    text: String,
}

/// Finds people and groups to share something with, at most 20.
#[get("/api/somebody")]
async fn somebody(
    State(db): State<Db>,
    _: LoggedIn,
    Query(Who { text }): Query<Who>,
) -> ApiResult<Json<Vec<Somebody>>> {
    if text.contains('\0') {
        return Ok(Json(vec![]));
    }
    Ok(Json(access::somebody(&db, text.trim()).await?))
}

/// Everybody who may open this, also because of a folder above.
#[get("/api/items/{id}/access")]
async fn who(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Access>>> {
    let mut db = db.acquire().await?;
    need_to_share(&mut db, &me, id).await?;
    Ok(Json(access::list(&mut *db, id).await?))
}

#[derive(Deserialize, ToSchema)]
struct Give {
    /// Either a person or a group.
    person: Option<Uuid>,
    group: Option<Uuid>,
    /// View, edit or manage.
    level: Level,
}

/// Opens this for a person or a group, or changes what they may do.
#[put("/api/items/{id}/access")]
async fn give(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(Give { person, group, level }): Json<Give>,
) -> ApiResult<StatusCode> {
    if person.is_some() == group.is_some() || level == Level::Owner {
        let text = "Choose one person or one group, and what they may do: view, edit or manage.";
        return Err(ApiError::bad_request(text));
    }
    let mut tx = db.begin().await?;
    let node = need_to_change(&mut tx, &me, id).await?;
    match access::give(&mut *tx, id, person, group, level, me.session.person).await? {
        Given::New => news::shared(&mut *tx, &node, (person, group), me.session.person).await?,
        Given::Changed => {}
        Given::NoSuchPerson => return Err(ApiError::not_found("This person does not exist.")),
        Given::IsOwner => return Err(ApiError::conflict("This is the owner.")),
    }
    changes::add(&mut *tx, node.drive, &[id], Kind::Shared).await?;
    let detail = json!({ "name": node.name, "to": person.or(group), "level": level });
    actions::add_about(&mut *tx, me.who(), What::AccessGiven, &node, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Closes this for a person or a group again. What was shared on a folder above still counts.
#[delete("/api/items/{id}/access/{access}")]
async fn take(
    State(db): State<Db>,
    me: LoggedIn,
    Path((id, access)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let node = need_to_change(&mut tx, &me, id).await?;
    if let Some(from) = access::take(&mut *tx, id, access).await? {
        changes::add(&mut *tx, node.drive, &[id], Kind::Shared).await?;
        news::not_shared(&mut *tx, id, from).await?;
        let detail = json!({ "name": node.name, "from": from });
        actions::add_about(&mut *tx, me.who(), What::AccessTaken, &node, detail).await?;
        tx.commit().await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
