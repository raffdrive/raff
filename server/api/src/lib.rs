//! The server: web addresses and nothing else. No SQL, and it never looks inside a file.

use std::time::Duration;

use axkit::axum::Router;
use raff_core::disk::Disk;
use raff_core::vault::Vault;
use raff_db::Db;
use tokio::time::sleep;

use crate::cleaning::{Cleaner, Wake};
use crate::device::Proxies;
use crate::limits::Limits;
use crate::login::SetupCode;
use crate::oidc::Oidc;
use crate::trash::KeepDays;

mod admin;
mod bundles;
pub mod cleaning;
mod codes;
pub mod device;
mod downloads;
pub mod env;
mod files;
mod limits;
pub mod login;
pub mod oidc;
mod passkeys;
pub mod people;
mod saving;
mod sso;
mod step;
pub mod trash;
mod uploads;
mod web;

/// Everything Raff answers to.
pub fn server(
    db: Db,
    vault: Vault,
    disk: Disk,
    keep: KeepDays,
    proxies: Proxies,
    setup_code: SetupCode,
    sso: env::Sso,
) -> Result<axkit::Server, String> {
    let limits = Limits::default();
    let wake = Wake::default();
    let oidc = Oidc::new(vault.clone()).map_err(|e| format!("cannot prepare for SSO: {e}"))?;
    let server = axkit::Server::new("Raff", env!("CARGO_PKG_VERSION"))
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
        .task("sso", {
            let (db, oidc, sso) = (db.clone(), oidc.clone(), sso.clone());
            |stop| async move {
                stop.run_until_cancelled(sso.keep_trying(&db, &oidc)).await;
                stop.cancelled().await; // a task that ends would end the server
                Ok::<_, String>(())
            }
        })
        .state(db)
        .state(sso)
        .state(proxies)
        .state(setup_code)
        .state(limits)
        .state(vault)
        .state(disk)
        .state(keep)
        .state(wake)
        .state(uploads::Running::default())
        .state(oidc);
    Ok(server)
}
