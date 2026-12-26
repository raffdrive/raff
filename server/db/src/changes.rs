//! What changed, for open websites and phones. They ask from time to time for everything after the
//! last one they know, so they never have to load all folders again.

use std::fmt;
use std::str::FromStr;

use serde::Serialize;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use utoipa::ToSchema;
use uuid::Uuid;

/// After so many days a change is forgotten.
const DAYS: i32 = 90;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Kind {
    /// New, or with a new version.
    Saved,
    /// In another folder or with another name.
    Moved,
    Trashed,
    Restored,
    /// Somebody else may open it now, or not any more.
    Shared,
}

/// In the same transaction as the change itself, so nobody can miss it.
pub async fn add(db: impl PgExecutor<'_>, drive: Uuid, nodes: &[Uuid], kind: Kind) -> Result<()> {
    query!(
        "insert into changes (drive_id, node_id, kind) select $1, id, $3 from unnest($2::uuid[]) id",
        drive,
        nodes,
        kind as _
    )
    .execute(db)
    .await
    .map(drop)
}

/// The same for something that is not in this folder any more. Whoever could open that folder hears
/// it too, even if they may not open where it is now.
pub async fn left(
    db: impl PgExecutor<'_>,
    drive: Uuid,
    node: Uuid,
    from: Uuid,
    kind: Kind,
) -> Result<()> {
    query!(
        "insert into changes (drive_id, node_id, from_id, kind) values ($1, $2, $3, $4)",
        drive,
        node,
        from,
        kind as _
    )
    .execute(db)
    .await
    .map(drop)
}

/// A place in the list of changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Which list it is. After a restore from a backup it is another one.
    pub list: i64,
    /// The save it belongs to, and which change of it.
    pub tx: u64,
    pub id: i64,
    /// When it was given out, in seconds. Too long ago, and changes after it are forgotten already.
    pub at: i64,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}.{}", self.list, self.tx, self.id, self.at)
    }
}

impl FromStr for Place {
    type Err = ();

    fn from_str(text: &str) -> std::result::Result<Self, ()> {
        let parts: Vec<_> = text.split('.').collect();
        let [list, tx, id, at] = parts[..] else { return Err(()) };
        let number = |text: &str| text.parse().map_err(drop);
        let tx = tx.parse().map_err(drop)?;
        Ok(Self { list: number(list)?, tx, id: number(id)?, at: number(at)? })
    }
}

/// The place after everything that is finished. Two saves can finish in another order than they
/// began, so everything after the oldest one that is still running comes later. If other programs use
/// the same Postgres, their long transactions also count.
pub async fn end(db: impl PgExecutor<'_>) -> Result<Place> {
    let now = query!(
        r#"select
             hashint8extended(system_identifier, timeline_id::bigint * 4294967296
               + 'changes'::regclass::oid::bigint) as "list!",
             pg_snapshot_xmin(pg_current_snapshot())::text as "tx!",
             extract(epoch from now())::bigint as "at!"
           from pg_control_system(), pg_control_checkpoint()"#
    );
    let now = now.fetch_one(db).await?;
    let tx = now.tx.parse().map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    Ok(Place { list: now.list, tx, id: 0, at: now.at })
}

impl Place {
    /// Is everything between this place and the end still in the list?
    pub fn is_known(&self, end: &Self) -> bool {
        let too_old = end.at - i64::from(DAYS - 1) * 24 * 60 * 60;
        self.list == end.list && self.tx <= end.tx && self.at > too_old
    }
}

/// A file or folder that changed.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChangedItem {
    #[serde(skip)]
    pub tx: String,
    #[serde(skip)]
    pub id: i64,
    pub drive: Uuid,
    pub item: Uuid,
    /// The folder it is in now. Nothing if this person may not open that folder, if it is the top
    /// folder of a drive, or if it is gone.
    pub folder: Option<Uuid>,
    /// The folder it left, if this person may open that one.
    pub from: Option<Uuid>,
    /// Saved, moved, trashed, restored or shared. A newer Raff may know more.
    pub kind: String,
    /// This person may know about it.
    #[serde(skip)]
    pub is_visible: bool,
    /// Something that this person can open is somewhere in it, but they cannot open this one.
    #[serde(skip)]
    pub is_above: bool,
}

/// The changes between two places, in all drives in which this person can open something. The
/// oldest first.
pub async fn list(
    db: impl PgExecutor<'_>,
    person: Uuid,
    after: &Place,
    end: &Place,
    most: i64,
) -> Result<Vec<ChangedItem>> {
    query_as!(
        ChangedItem,
        r#"with mine as (
             select node_id as id from access where person_id = $1
             union
             select a.node_id from group_members m join access a using (group_id)
             where m.person_id = $1
           ), drives as (
             select n.drive_id, bool_or(n.parent_id is null) as is_whole
             from mine join nodes n on n.id = mine.id group by n.drive_id
           ), above as (
             select up.id from mine join nodes n on n.id = mine.id
             cross join lateral way_up(n.parent_id) up
           )
           select c.tx::text as "tx!", c.id, c.drive_id as drive, c.node_id as item, c.kind,
             case when d.is_whole and n.drive_id = d.drive_id
               or access_of($1, n.parent_id) is not null then n.parent_id end as folder,
             case when d.is_whole or access_of($1, c.from_id) is not null then c.from_id end
               as "from",
             d.is_whole or exists (select from way_up(c.node_id) up join mine on mine.id = up.id)
               or exists (select from way_up(c.from_id) up join mine on mine.id = up.id)
               as "is_visible!",
             not d.is_whole and c.node_id in (select id from above)
               and c.kind in ('moved', 'trashed', 'restored') as "is_above!"
           from drives d cross join lateral (
             select * from changes c
             where c.drive_id = d.drive_id and (c.tx, c.id) > ($2::text::xid8, $3)
               and c.tx < $4::text::xid8
             order by c.tx, c.id limit $5
           ) c
           left join nodes n on n.id = c.node_id
           order by c.tx, c.id limit $5"#,
        person,
        after.tx.to_string(),
        after.id,
        end.tx.to_string(),
        most
    )
    .fetch_all(db)
    .await
}

/// Did something close for this person between two places, or did they come into a group?
pub async fn is_other_access(
    db: impl PgExecutor<'_>,
    person: Uuid,
    after: &Place,
    end: &Place,
) -> Result<bool> {
    query_scalar!(
        r#"select exists (
             select from access_changes
             where person_id = $1 and tx >= $2::text::xid8 and tx < $3::text::xid8
           ) as "is!""#,
        person,
        after.tx.to_string(),
        end.tx.to_string()
    )
    .fetch_one(db)
    .await
}

pub async fn forget_old(db: impl PgExecutor<'_>) -> Result<()> {
    query!("delete from changes where at < now() - make_interval(days => $1)", DAYS)
        .execute(db)
        .await
        .map(drop)
}
