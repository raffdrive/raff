//! The server: web addresses and nothing else. No SQL, and it never looks inside a file.

use std::sync::Arc;
use std::time::Duration;

use axkit::axum::Router;
use axkit::axum::middleware::from_fn;
use raff_core::disk::Disk;
use raff_core::vault::Vault;
use raff_db::Db;
use tokio::time::sleep;

use crate::cleaning::{Cleaner, Wake};
use crate::device::Proxies;
use crate::drives::FixedLimit;
use crate::films::Player;
use crate::limits::Limits;
use crate::login::SetupCode;
use crate::looking::Looking;
use crate::mail::{MailServer, Post};
use crate::newest::Newest;
use crate::oidc::Oidc;
use crate::push::Push;
use crate::scanning::Scanning;
use crate::telling::Telling;
use crate::trash::KeepDays;
use crate::turns::Turns;
use crate::watch::Watch;

mod access;
mod activity;
mod admin;
mod apps;
mod broken;
mod bundles;
mod changes;
mod choices;
pub mod cleaning;
mod codes;
mod compare;
pub mod device;
mod downloads;
pub mod drives;
mod edits;
pub mod env;
pub mod export;
mod files;
mod films;
mod filters;
mod groups;
pub mod import;
mod inside;
mod keeps;
mod labels;
mod languages;
pub mod learning;
mod letters;
mod limits;
mod links;
mod lists;
pub mod login;
pub mod looking;
mod made;
pub mod mail;
pub mod migrate;
mod network;
pub mod newest;
mod news;
mod offers;
pub mod oidc;
mod passkeys;
pub mod people;
mod pictures;
mod previews;
pub mod push;
pub mod reading;
mod saved_searches;
mod saving;
pub mod scanning;
mod search;
mod similar;
mod sso;
mod step;
mod storage;
mod tags;
pub mod tasks;
pub mod telling;
pub mod trash;
mod tree;
mod turns;
mod unpack;
mod uploads;
mod visitors;
pub mod watch;
mod web;
mod zips;

/// Where the files are, and what happens to them there.
pub struct Storage {
    pub disk: Disk,
    pub keep: KeepDays,
    pub limit: FixedLimit,
    pub scanning: Scanning,
    pub looking: Looking,
}

/// What environment variables say, and nobody can change on the website.
#[derive(Clone, Default)]
pub struct Env {
    pub sso: env::Sso,
    pub mail: MailServer,
    pub push: push::Rules,
    pub search: env::Search,
    pub newest: Newest,
    pub links: env::Links,
}

/// Raff can be reached at one port or two.
pub struct Ports {
    pub everything: axkit::Server,
    /// Only what somebody with a public link needs, for the internet. Behind exactly one proxy.
    pub links: axkit::Server,
}

/// Everything Raff answers to.
pub fn server(
    db: Db,
    vault: Vault,
    Storage { disk, keep, limit, scanning, looking }: Storage,
    proxies: Proxies,
    setup_code: SetupCode,
    Env { sso, mail, push, search, newest, links }: Env,
) -> Result<Ports, String> {
    let limits = Limits::default();
    let (wake, turns) = (Wake::default(), Turns::default());
    let post = Post::new(vault.clone(), mail);
    let push =
        Push::new(vault.clone(), push).map_err(|e| format!("cannot prepare for push: {e}"))?;
    let oidc = Oidc::new(vault.clone()).map_err(|e| format!("cannot prepare for SSO: {e}"))?;
    let player = Player {
        disk: disk.clone(),
        looking: looking.clone(),
        turns: turns.clone(),
        known: Arc::default(),
    };
    // Whoever tries passwords at one port is also slower at the other: both have the same limits.
    let public = axkit::Server::new("Raff", env!("CARGO_PKG_VERSION"))
        .only(visitors::ROUTES)
        .router(Router::new().fallback(web::link_page))
        .layer(|all| all.layer(from_fn(languages::speak)))
        .state(player.clone())
        .state(db.clone())
        .state(Proxies(1))
        .state(limits.clone())
        .state(vault.clone())
        .state(disk.clone())
        .state(scanning.clone())
        .state(looking.clone());
    let everything = axkit::Server::new("Raff", env!("CARGO_PKG_VERSION"))
        .router(Router::new().fallback(web::page))
        .ready("database", {
            let db = db.clone();
            move || {
                let db = db.clone();
                async move { raff_db::ping(&db).await.map_err(|e| e.to_string()) }
            }
        })
        .task("limits", {
            let limits = limits.clone();
            |stop| async move {
                let minute = Duration::from_mins(1);
                while stop.run_until_cancelled(sleep(minute)).await.is_some() {
                    limits.tidy();
                }
                Ok::<_, String>(())
            }
        })
        .task("housekeeping", {
            let db = db.clone();
            |stop| async move {
                let hour = Duration::from_hours(1);
                while stop.run_until_cancelled(sleep(hour)).await.is_some() {
                    if let Err(error) = raff_db::keep_house(&db).await {
                        tracing::error!(%error, "housekeeping failed, trying again in an hour");
                    }
                }
                Ok::<_, String>(())
            }
        })
        .task("cleaning", {
            let cleaner = Cleaner { db: db.clone(), disk: disk.clone(), days: keep.0 };
            let wake = wake.clone();
            |stop| async move {
                cleaner.run(wake, stop).await;
                Ok::<_, String>(())
            }
        })
        .task("scanning", {
            let (scanning, db, disk) = (scanning.clone(), db.clone(), disk.clone());
            |stop| async move {
                stop.run_until_cancelled(scanning.run(db, disk)).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("watch", {
            let watch = Watch { db: db.clone(), disk: disk.clone(), scanning: scanning.clone() };
            |stop| async move {
                stop.run_until_cancelled(watch.run()).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("telling", {
            let telling = Telling { db: db.clone(), post: post.clone() };
            |stop| async move {
                stop.run_until_cancelled(telling.run()).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("push", {
            let (push, db) = (push.clone(), db.clone());
            |stop| async move {
                stop.run_until_cancelled(push.run(db)).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("looking", {
            let (looking, db, disk) = (looking.clone(), db.clone(), disk.clone());
            |stop| async move {
                stop.run_until_cancelled(looking.run(db, disk)).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("learning", {
            let (looking, db) = (looking.clone(), db.clone());
            |stop| async move {
                stop.run_until_cancelled(learning::run(looking, db)).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("reading", {
            let (looking, db, disk) = (looking.clone(), db.clone(), disk.clone());
            |stop| async move {
                stop.run_until_cancelled(reading::run(looking, db, disk)).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("newest", {
            let newest = newest.clone();
            |stop| async move {
                stop.run_until_cancelled(newest.run()).await;
                stop.cancelled().await;
                Ok::<_, String>(())
            }
        })
        .task("sso", {
            let (db, oidc, sso) = (db.clone(), oidc.clone(), sso.clone());
            |stop| async move {
                stop.run_until_cancelled(sso.keep_trying(&db, &oidc)).await;
                stop.cancelled().await; // a task that ends would end the server
                Ok::<_, String>(())
            }
        })
        // After the time limit of all others: a big file takes as long as it takes.
        .layer(|all| all.merge(network::routes()))
        .state(player)
        .layer(|all| all.layer(from_fn(languages::speak)))
        .state(turns)
        .state(db)
        .state(sso)
        .state(search)
        .state(links)
        .state(newest)
        .state(post)
        .state(push)
        .state(proxies)
        .state(setup_code)
        .state(limits)
        .state(vault)
        .state(disk)
        .state(keep)
        .state(limit)
        .state(wake)
        .state(scanning)
        .state(looking)
        .state(uploads::Running::default())
        .state(bundles::Places::default())
        .state(oidc);
    Ok(Ports { everything, links: public })
}
