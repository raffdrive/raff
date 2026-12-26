//! Admins say what must never be deleted.

use axkit::prelude::*;
use raff_db::Db;
use raff_db::actions::{self, What};
use raff_db::keeps::{self, Keep};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::Admin;
use crate::login::checked_name;

/// Everything that must never be deleted.
#[get("/api/admin/keeps")]
async fn list_keeps(State(db): State<Db>, _: Admin) -> ApiResult<Json<Vec<Keep>>> {
    Ok(Json(keeps::list(&db).await?))
}

#[derive(Deserialize, ToSchema)]
struct KeepThis {
    /// A file or folder. For a whole drive: its top folder.
    item: Uuid,
    /// Why, for whoever asks years later.
    reason: String,
}

#[derive(Serialize, ToSchema)]
struct NewKeep {
    id: Uuid,
}

/// From now on this is never deleted, with everything in it and all its versions. For everybody else
/// the trash works as always. They only notice that they cannot move anything out of it.
#[post("/api/admin/keeps")]
async fn add_keep(
    State(db): State<Db>,
    Admin(me): Admin,
    Json(new): Json<KeepThis>,
) -> ApiResult<Json<NewKeep>> {
    me.must_be_confirmed()?;
    let reason = checked_name(&new.reason)?;
    let mut tx = db.begin().await?;
    let id = keeps::add(&mut *tx, new.item, reason, me.session.person).await?;
    let id = id.ok_or_else(|| ApiError::not_found("This file or folder does not exist."))?;
    let detail = json!({ "keep": id, "item": new.item, "reason": reason });
    actions::add(&mut *tx, me.who(), What::KeepAdded, detail).await?;
    tx.commit().await?;
    Ok(Json(NewKeep { id }))
}

/// It can be deleted again. What is in the trash for too long already goes soon.
#[delete("/api/admin/keeps/{id}")]
async fn remove_keep(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    if let Some(item) = keeps::remove(&mut *tx, id).await? {
        let detail = json!({ "keep": id, "item": item });
        actions::add(&mut *tx, me.who(), What::KeepRemoved, detail).await?;
        tx.commit().await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
