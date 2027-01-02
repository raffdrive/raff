//! Who may do what with a file or folder, and with everything in it.

use serde::{Deserialize, Serialize};
use sqlx::{Error, PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

/// What somebody may do, from least to most.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Open and download.
    View,
    /// Also add, change and delete.
    Edit,
    /// Also decide who else may open it.
    Manage,
    /// It is in their own drive. Nobody can take this away.
    Owner,
}

/// The numbers leave room for levels in between. Of one that only a newer Raff knows, the lower
/// one counts.
impl From<i16> for Level {
    fn from(number: i16) -> Self {
        match number {
            40.. => Self::Owner,
            30.. => Self::Manage,
            20.. => Self::Edit,
            _ => Self::View,
        }
    }
}

impl From<Level> for i16 {
    fn from(level: Level) -> Self {
        match level {
            Level::View => 10,
            Level::Edit => 20,
            Level::Manage => 30,
            Level::Owner => 40,
        }
    }
}

/// One person or one group that may open something. If it is neither, it is a public link: then
/// everybody who has it can, and the name is that of what it opens.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    pub id: Uuid,
    pub person: Option<Uuid>,
    pub group: Option<Uuid>,
    pub name: String,
    pub level: Level,
    /// It was given here, and not on a folder above. Only here it can be changed.
    pub is_here: bool,
}

/// Everybody who may open this. Whoever has more than one line may do what the highest one says.
pub async fn list(db: impl PgExecutor<'_>, item: Uuid) -> Result<Vec<Access>> {
    query_as!(
        Access,
        r#"with up as materialized (select * from path_up($1)), found as (
             select a.id, a.person_id, a.group_id, coalesce(p.name, g.name) as name, a.level, up.depth
             from up join access a on a.node_id = up.id
             left join people p on p.id = a.person_id left join groups g on g.id = a.group_id
             union all
             select l.id, null, null, n.name, 10::smallint, up.depth
             from up join links l on l.node_id = up.id join nodes n on n.id = up.id
             where (l.expires_at is null or l.expires_at > now()) and is_alive(l)
           )
           select id as "id!", person_id as person, group_id as "group", name as "name!",
             level as "level!", depth = 0 as "is_here!"
           from found order by level desc, name collate by_name, id limit 1000"#,
        item
    )
    .fetch_all(db)
    .await
}

/// A person or a group that something can be shared with.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Somebody {
    pub id: Uuid,
    pub is_group: bool,
    pub name: String,
    /// Nothing for a group.
    pub email: Option<String>,
}

/// Groups with this in their name, and people with this in their name or email, by name, at most
/// 20. Those who are switched off are left out.
pub async fn somebody(db: impl PgExecutor<'_>, text: &str) -> Result<Vec<Somebody>> {
    query_as!(
        Somebody,
        r#"with found as materialized (
             select id, false as is_group, name, email, disabled_at from people
             where name || ' ' || email ilike '%' || $1 || '%'
             union all
             select id, true, name, null, null from groups where name ilike '%' || $1 || '%'
           )
           select id as "id!", is_group as "is_group!", name as "name!", email from found
           where disabled_at is null order by name collate by_name, id limit 20"#,
        crate::people::as_typed(text)
    )
    .fetch_all(db)
    .await
}

#[derive(Debug)]
pub enum Given {
    /// They could not open it before.
    New,
    /// They may do something else now.
    Changed,
    NoSuchPerson,
    /// They are the owner, and that never changes.
    IsOwner,
}

/// Opens something for a person or a group, or changes what they may do with it.
pub async fn give(
    db: impl PgExecutor<'_>,
    item: Uuid,
    person: Option<Uuid>,
    group: Option<Uuid>,
    level: Level,
    by: Uuid,
) -> Result<Given> {
    let done = query_scalar!(
        r#"insert into access as a (node_id, person_id, group_id, level, created_by)
         values ($1, $2, $3, $4, $5)
         on conflict (node_id, person_id, group_id)
           do update set level = excluded.level where a.level < 40
         returning xmax = 0 as "is_new!""#,
        item,
        person,
        group,
        i16::from(level),
        by
    );
    match done.fetch_optional(db).await {
        Ok(Some(true)) => Ok(Given::New),
        Ok(Some(false)) => Ok(Given::Changed),
        Ok(None) => Ok(Given::IsOwner),
        Err(Error::Database(e)) if e.is_foreign_key_violation() => Ok(Given::NoSuchPerson),
        Err(error) => Err(error),
    }
}

/// Opens something for a person or a group, but changes nothing if they have a line here already.
/// Says whether it did.
pub async fn add(
    db: impl PgExecutor<'_>,
    item: Uuid,
    (person, group): (Option<Uuid>, Option<Uuid>),
    level: Level,
    by: Option<Uuid>,
) -> Result<bool> {
    let done = query!(
        "insert into access (node_id, person_id, group_id, level, created_by)
         values ($1, $2, $3, $4, $5) on conflict do nothing",
        item,
        person,
        group,
        i16::from(level),
        by
    );
    Ok(done.execute(db).await?.rows_affected() == 1)
}

/// Closes it again. Says for which person or group. Nothing if there is no such line here, or if it
/// is the owner.
pub async fn take(db: impl PgExecutor<'_>, item: Uuid, id: Uuid) -> Result<Option<Uuid>> {
    query_scalar!(
        r#"delete from access where id = $2 and node_id = $1 and level < 40
           returning coalesce(person_id, group_id) as "who!""#,
        item,
        id
    )
    .fetch_optional(db)
    .await
}
