//! What happened to a file or folder, out of the record in actions.rs.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgExecutor, Result, query, query_as};
use time::{OffsetDateTime, serde::rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::files::Node;

/// Everything out of [`crate::actions::What`] that has to do with a file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "camelCase")]
pub enum Did {
    FolderAdded,
    FileAdded,
    /// A new version of a file that was there.
    FileSaved,
    Moved,
    Copied,
    Renamed,
    Trashed,
    Restored,
    VersionRestored,
    Deleted,
    TrashEmptied,
    VirusFound,
    AccessGiven,
    AccessTaken,
    LinkMade,
    LinkChanged,
    LinkRemoved,
    LinkOpened,
}

#[derive(Debug)]
pub struct Line {
    pub at: OffsetDateTime,
    pub id: Uuid,
    /// The name of who did it. Nothing for a visitor with a link, or if Raff did it by itself.
    pub person: Option<String>,
    pub did: Did,
    pub node: Uuid,
    /// If it is not here any more, the name it had then.
    pub name: String,
    pub is_folder: bool,
    pub is_here: bool,
    pub detail: Value,
}

/// The last line of a part: the next part comes after it.
#[derive(Debug, Serialize, Deserialize)]
pub struct After(#[serde(with = "rfc3339")] OffsetDateTime, Uuid);

impl From<&Line> for After {
    fn from(last: &Line) -> Self {
        Self(last.at, last.id)
    }
}

/// What happened to this and to everything directly in it, the newest first. Who can open it is only
/// for those who manage it. Whoever may only look hears nothing about what is not here any more.
pub async fn of(
    db: impl PgExecutor<'_>,
    item: &Node,
    after: Option<&After>,
    most: i64,
) -> Result<Vec<Line>> {
    query_as!(
        Line,
        r#"select a.at as "at!", a.id as "id!", a.action as "did!: Did", a.node_id as "node!",
             (select name from people where id = a.person_id) as person,
             coalesce(n.name, a.detail ->> 'name', '') as "name!",
             coalesce(n.kind = 'folder', false) as "is_folder!", n.id is not null as "is_here!",
             a.detail as "detail!"
           from (
             select * from actions where node_id = $1
             union all
             select * from actions where folder_id = $1
             union all
             select * from actions where action = 'moved' and detail ->> 'from' = $1::uuid::text
               and folder_id is distinct from $1
           ) a
           left join nodes n
             on n.id = a.node_id and n.trashed_at is null and (n.id = $1 or n.parent_id = $1)
           where (a.at, a.id) < (coalesce($3, timestamptz 'infinity'),
               coalesce($4, uuid 'ffffffff-ffff-ffff-ffff-ffffffffffff'))
             and ($2::smallint >= 30 or a.action not like all ('{access%,link%}'))
             and ($2::smallint >= 20 or n.id is not null)
           order by a.at desc, a.id desc
           limit $5"#,
        item.id,
        i16::from(item.level),
        after.map(|after| after.0),
        after.map(|after| after.1),
        most
    )
    .fetch_all(db)
    .await
}

/// What these folders, people and groups are called. A folder that this person may not open is left
/// out. The top folder of a drive has an empty name.
pub async fn names(
    db: impl PgExecutor<'_>,
    person: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, String>> {
    let names = query!(
        r#"select id as "id!", name as "name!" from nodes
           where id = any($2) and access_of($1, id) is not null
           union all
           select id, name from people where id = any($2)
           union all
           select id, name from groups where id = any($2)"#,
        person,
        ids
    );
    Ok(names.fetch_all(db).await?.into_iter().map(|it| (it.id, it.name)).collect())
}
