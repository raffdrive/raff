//! Admins put people into groups, so that nobody has to share something with 400 people one by one.

use axkit::prelude::*;
use raff_db::actions::{self, What};
use raff_db::groups::{self, Group, Member};
use raff_db::{Db, PgExecutor, news};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::device::Admin;
use crate::login::checked_name;

fn taken() -> ApiError {
    ApiError::conflict("There is already a group with this name.")
}

/// Its name.
async fn need_group(db: impl PgExecutor<'_>, id: Uuid) -> ApiResult<String> {
    let name = groups::name(db, id).await?;
    name.ok_or_else(|| ApiError::not_found("This group does not exist."))
}

/// All groups by name.
#[get("/api/admin/groups")]
async fn list_groups(State(db): State<Db>, _: Admin) -> ApiResult<Json<Vec<Group>>> {
    Ok(Json(groups::list(&db).await?))
}

#[derive(Deserialize, ToSchema)]
struct GroupName {
    name: String,
}

#[derive(Serialize, ToSchema)]
struct NewGroup {
    id: Uuid,
}

/// Makes a new group.
#[post("/api/admin/groups")]
async fn add_group(
    State(db): State<Db>,
    Admin(me): Admin,
    Json(GroupName { name }): Json<GroupName>,
) -> ApiResult<Json<NewGroup>> {
    me.must_be_confirmed()?;
    let name = checked_name(&name)?;
    let mut tx = db.begin().await?;
    let id = groups::add(&mut *tx, name).await?.ok_or_else(taken)?;
    let detail = json!({ "group": id, "name": name });
    actions::add(&mut *tx, me.who(), What::GroupAdded, detail).await?;
    tx.commit().await?;
    Ok(Json(NewGroup { id }))
}

/// Gives a group another name.
#[put("/api/admin/groups/{id}")]
async fn rename_group(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
    Json(GroupName { name }): Json<GroupName>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let name = checked_name(&name)?;
    let mut tx = db.begin().await?;
    let old = need_group(&mut *tx, id).await?;
    groups::rename(&mut *tx, id, name).await?.then_some(()).ok_or_else(taken)?;
    let detail = json!({ "group": id, "from": old, "to": name });
    actions::add(&mut *tx, me.who(), What::GroupRenamed, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes a group. What was open for it closes for everybody in it.
#[delete("/api/admin/groups/{id}")]
async fn remove_group(
    State(db): State<Db>,
    Admin(me): Admin,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    let name = need_group(&mut *tx, id).await?;
    news::not_in_group(&mut *tx, id, None).await?;
    groups::remove(&mut *tx, id).await?;
    let detail = json!({ "group": id, "name": name });
    actions::add(&mut *tx, me.who(), What::GroupRemoved, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Everybody in a group.
#[get("/api/admin/groups/{id}/people")]
async fn list_members(
    State(db): State<Db>,
    _: Admin,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Member>>> {
    need_group(&db, id).await?;
    Ok(Json(groups::members(&db, id).await?))
}

/// Adds somebody to a group.
#[put("/api/admin/groups/{id}/people/{person}")]
async fn add_member(
    State(db): State<Db>,
    Admin(me): Admin,
    Path((id, person)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    let name = need_group(&mut *tx, id).await?;
    if !groups::add_member(&mut *tx, id, person).await? {
        return Err(ApiError::not_found("This person does not exist."));
    }
    let detail = json!({ "group": id, "name": name, "person": person });
    actions::add(&mut *tx, me.who(), What::GroupPersonAdded, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes somebody out of a group.
#[delete("/api/admin/groups/{id}/people/{person}")]
async fn remove_member(
    State(db): State<Db>,
    Admin(me): Admin,
    Path((id, person)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    me.must_be_confirmed()?;
    let mut tx = db.begin().await?;
    let name = need_group(&mut *tx, id).await?;
    news::not_in_group(&mut *tx, id, Some(person)).await?;
    groups::remove_member(&mut *tx, id, person).await?;
    let detail = json!({ "group": id, "name": name, "person": person });
    actions::add(&mut *tx, me.who(), What::GroupPersonRemoved, detail).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
