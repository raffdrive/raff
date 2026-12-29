//! The record of who did what. Lines are added, never changed.

use std::net::IpAddr;

use serde_json::Value;
use sqlx::{PgExecutor, Result, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::files::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum What {
    Setup,
    Login,
    LoginFailed,
    Logout,
    DeviceCancelled,
    ProgramAdded,
    PersonAdded,
    PersonChanged,
    PersonInvited,
    InvitationUsed,
    PasswordChanged,
    CodeOn,
    CodeOff,
    PasskeyAdded,
    PasskeyRemoved,
    SsoAdded,
    SsoChanged,
    SsoRemoved,
    SsoConnected,
    SsoDisconnected,
    OnlySsoOn,
    OnlySsoOff,
    AddressChanged,
    FolderAdded,
    FileAdded,
    /// A new version of a file that is there.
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
    GroupAdded,
    GroupRenamed,
    GroupRemoved,
    GroupPersonAdded,
    GroupPersonRemoved,
    DriveAdded,
    DriveChanged,
    DriveRemoved,
    LimitChanged,
    KeepAdded,
    KeepRemoved,
    MailChanged,
    MailRemoved,
    ReadingOn,
    ReadingOff,
    LearningOn,
    LearningOff,
}

/// Who did it, and from where.
#[derive(Debug, Clone, Copy, Default)]
pub struct Who {
    pub person: Option<Uuid>,
    pub session: Option<Uuid>,
    pub ip: Option<IpAddr>,
}

#[derive(Debug)]
pub struct Line {
    pub at: OffsetDateTime,
    /// One of [`What`], or something that only a newer Raff knows.
    pub what: String,
    pub ip: Option<String>,
    pub detail: Value,
}

/// Adds one line.
pub async fn add(db: impl PgExecutor<'_>, who: Who, what: What, detail: Value) -> Result<()> {
    query!(
        "insert into actions (person_id, session_id, ip, action, detail)
         values ($1, $2, $3::text::inet, $4, $5)",
        who.person,
        who.session,
        who.ip.map(|ip| ip.to_string()),
        what as _,
        detail
    )
    .execute(db)
    .await
    .map(drop)
}

/// Adds one line about a file or folder. Always after it is done, so it knows where that is now.
pub async fn add_about(
    db: impl PgExecutor<'_>,
    who: Who,
    what: What,
    node: &Node,
    detail: Value,
) -> Result<()> {
    query!(
        "insert into actions
           (person_id, session_id, ip, action, drive_id, node_id, detail, folder_id)
         select $1, $2, $3::text::inet, $4, $5, $6, $7, (select parent_id from nodes where id = $6)",
        who.person,
        who.session,
        who.ip.map(|ip| ip.to_string()),
        what as _,
        node.drive,
        node.id,
        detail
    )
    .execute(db)
    .await
    .map(drop)
}

/// Adds one line for each of these files or folders. The detail is only their name.
pub async fn add_all(
    db: impl PgExecutor<'_>,
    who: Who,
    what: What,
    drive: Uuid,
    nodes: &[Uuid],
) -> Result<()> {
    query!(
        "insert into actions
           (person_id, session_id, ip, action, drive_id, node_id, detail, folder_id)
         select $1, $2, $3::text::inet, $4, $5, id, jsonb_build_object('name', name), parent_id
         from nodes where id = any($6)",
        who.person,
        who.session,
        who.ip.map(|ip| ip.to_string()),
        what as _,
        drive,
        nodes
    )
    .execute(db)
    .await
    .map(drop)
}

/// The newest lines of one person.
pub async fn of_person(db: impl PgExecutor<'_>, person: Uuid) -> Result<Vec<Line>> {
    query_as!(
        Line,
        "select at, action as what, host(ip) as ip, detail
           from actions
           where person_id = $1
           order by at desc
           limit 100",
        person
    )
    .fetch_all(db)
    .await
}

/// Makes the parts for the coming months.
pub async fn make_room(db: impl PgExecutor<'_>) -> Result<()> {
    query!("select make_room_for_actions()").execute(db).await.map(drop)
}

/// Did they ever log in?
pub async fn has_logged_in(db: impl PgExecutor<'_>, person: Uuid) -> Result<bool> {
    query_scalar!(
        r#"select exists (select from actions where person_id = $1 and action = 'login') as "is!""#,
        person
    )
    .fetch_one(db)
    .await
}
