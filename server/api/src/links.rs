//! Making public links. What strangers can do with one is in visitors.rs.

use axkit::prelude::*;
use raff_core::vault::Vault;
use raff_core::{key, password};
use raff_db::access::Level;
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, Node};
use raff_db::links::{self, Link};
use raff_db::{Db, PgExecutor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use time::{OffsetDateTime, serde::rfc3339};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::env;
use crate::files::need;
use crate::login::{address, busy};

/// The number of tries is limited, and whoever tries needs the link too. So it can be shorter than
/// the password of an account.
const SHORTEST_PASSWORD: usize = 6;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct PublicLink {
    /// The link itself.
    address: String,
    has_password: bool,
    #[serde(with = "rfc3339::option")]
    expires_at: Option<OffsetDateTime>,
    /// The name of who made it, or changed it last.
    created_by: String,
    /// How often somebody opened it. The same browser counts once a day.
    opened: i64,
    #[serde(with = "rfc3339::option")]
    last_opened_at: Option<OffsetDateTime>,
}

/// For which place in the database its key is locked.
pub fn place(id: Uuid) -> String {
    format!("link {id}")
}

/// Something that I manage. A whole drive never gets a link.
async fn need_item(db: impl PgExecutor<'_>, me: &LoggedIn, id: Uuid) -> ApiResult<Node> {
    let node = need(db, me, id, Level::Manage).await?;
    let whole = || ApiError::conflict("A whole drive cannot have a link. Choose a folder in it.");
    node.parent.is_some().then_some(node).ok_or_else(whole)
}

fn open_key(vault: &Vault, link: &Link) -> ApiResult<String> {
    let key = vault.unlock(&place(link.id), &link.key_locked);
    key.ok_or_else(|| ApiError::internal("the key of a link cannot be opened"))
}

/// The key comes after a `#`, so the browser never sends it and no proxy writes it down.
async fn show(
    db: impl PgExecutor<'_>,
    public: env::Links,
    link: Link,
    key: &str,
) -> ApiResult<PublicLink> {
    let address = match public.address {
        Some(address) => address,
        None => address(db).await?,
    };
    Ok(PublicLink {
        address: format!("{address}/s#{key}"),
        has_password: link.password_hash.is_some(),
        expires_at: link.expires_at,
        created_by: link.created_by,
        opened: link.opened,
        last_opened_at: link.last_opened_at,
    })
}

/// The public link of a file or folder, if it has one.
#[get("/api/items/{id}/link")]
async fn get_link(
    State(db): State<Db>,
    State(vault): State<Vault>,
    State(public): State<env::Links>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Option<PublicLink>>> {
    need_item(&db, &me, id).await?;
    let Some(link) = links::of(&db, id).await? else { return Ok(Json(None)) };
    let key = open_key(&vault, &link)?;
    Ok(Json(Some(show(&db, public, link, &key).await?)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct LinkRules {
    /// Without it, the password stays as it is. An empty one takes it away.
    password: Option<String>,
    /// Without it, the end stays as it is. With `null` it works until somebody removes it.
    #[serde(default, deserialize_with = "a_new_end")]
    #[schema(value_type = Option<String>, format = DateTime)]
    expires_at: Option<Option<OffsetDateTime>>,
}

fn a_new_end<'de, D: Deserializer<'de>>(
    end: D,
) -> Result<Option<Option<OffsetDateTime>>, D::Error> {
    rfc3339::option::deserialize(end).map(Some)
}

/// Makes a public link: whoever has it can look and download without an account. If there is one
/// already, it stays the same and only its rules change.
#[put("/api/items/{id}/link")]
async fn set_link(
    State(db): State<Db>,
    State(vault): State<Vault>,
    State(public): State<env::Links>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Json(rules): Json<LinkRules>,
) -> ApiResult<Json<PublicLink>> {
    need_item(&db, &me, id).await?;
    let new_password = match rules.password {
        None => None,
        Some(password) if password.is_empty() => Some(None),
        Some(password) if password.chars().count() < SHORTEST_PASSWORD => {
            let text = format!("The password needs at least {SHORTEST_PASSWORD} characters.");
            return Err(ApiError::bad_request(text));
        }
        Some(password) => Some(Some(password::hash(password).await.ok_or_else(busy)?)),
    };
    let mut tx = db.begin().await?;
    // Two people can make one at the same moment. It has to be the same one for both.
    files::lock(&mut *tx, id).await?;
    let node = need_item(&mut *tx, &me, id).await?;
    let old = links::of(&mut *tx, id).await?;
    let what = if old.is_some() { What::LinkChanged } else { What::LinkMade };
    let (mut link, key) = match old {
        Some(link) => {
            let key = open_key(&vault, &link)?;
            (link, key)
        }
        None => {
            let (id, key) = (Uuid::now_v7(), key::new()?);
            let key_locked = vault.lock(&place(id), &key);
            let key_locked = key_locked.ok_or_else(|| ApiError::internal("cannot lock a key"))?;
            let link = Link {
                id,
                key_locked,
                password_hash: None,
                expires_at: None,
                created_by: String::new(),
                opened: 0,
                last_opened_at: None,
            };
            (link, key)
        }
    };
    link.password_hash = new_password.unwrap_or(link.password_hash);
    link.expires_at = rules.expires_at.unwrap_or(link.expires_at);
    link.created_by = me.session.name.clone();
    links::save(&mut *tx, id, &link, &key::fingerprint(&key), me.session.person).await?;
    changes::add(&mut *tx, node.drive, &[id], Kind::Shared).await?;
    let expires_at = link.expires_at.map(|at| at.to_string());
    let detail = json!({ "name": node.name, "hasPassword": link.password_hash.is_some(), "expiresAt": expires_at });
    actions::add_about(&mut *tx, me.who(), what, &node, detail).await?;
    let shown = show(&mut *tx, public, link, &key).await?;
    tx.commit().await?;
    Ok(Json(shown))
}

/// Takes the public link away. Whoever has it finds nothing any more.
#[delete("/api/items/{id}/link")]
async fn remove_link(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let mut tx = db.begin().await?;
    let node = need_item(&mut *tx, &me, id).await?;
    if links::remove(&mut *tx, id).await? {
        changes::add(&mut *tx, node.drive, &[id], Kind::Shared).await?;
        let detail = json!({ "name": node.name });
        actions::add_about(&mut *tx, me.who(), What::LinkRemoved, &node, detail).await?;
        tx.commit().await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
