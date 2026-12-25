//! The server: web addresses and nothing else. No SQL, and it never looks inside a file.

use axkit::axum::Router;
use raff_db::Db;

mod web;

/// Everything Raff answers to.
pub fn server(db: Db) -> axkit::Server {
    axkit::Server::new("Raff", env!("CARGO_PKG_VERSION"))
        .router(Router::new().fallback(web::page))
        .ready("database", {
            let db = db.clone();
            move || {
                let db = db.clone();
                async move { raff_db::ping(&db).await.map_err(|e| e.to_string()) }
            }
        })
        .state(db)
}
