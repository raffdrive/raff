//! What environment variables say about logging in and the search. At every start they are written
//! into the database, so everything else looks only there. While one is set, admins see it on the
//! website but cannot change it.

use std::time::Duration;

use raff_db::{Db, learning, reading, sso};
use serde::{Deserialize, Serialize};
use tokio::time::sleep;

use crate::admin::find;
use crate::oidc::Oidc;

/// The variables that start with `RAFF__SSO__`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sso {
    pub address: String,
    pub client_id: String,
    /// Empty if the SSO gave us none, because PKCE is enough for it.
    pub client_secret: String,
    /// What people read on the button.
    pub name: Option<String>,
    pub new_people: bool,
    /// Nobody gets in without an SSO.
    pub only: Option<bool>,
}

impl Sso {
    /// Before anybody can ask for something.
    pub async fn start(&self, db: &Db) -> Result<(), String> {
        let [address, id, secret] = [&self.address, &self.client_id, &self.client_secret]
            .map(|part| !part.trim().is_empty());
        if address != id || (secret && !id) {
            return Err("an SSO needs RAFF__SSO__ADDRESS and RAFF__SSO__CLIENT_ID, and \
                        RAFF__SSO__CLIENT_SECRET if it gave you one"
                .into());
        }
        if id && !secret {
            tracing::info!("the SSO has no RAFF__SSO__CLIENT_SECRET, so only PKCE is used");
        }
        if let Some(only) = self.only {
            sso::set_only(db, only).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Adds the SSO as soon as it can be reached. One that we know already needs no answer.
    pub async fn keep_trying(&self, db: &Db, oidc: &Oidc) {
        while let Err(trouble) = self.save(db, oidc).await {
            tracing::warn!(trouble, "cannot add the SSO yet, trying again in ten seconds");
            sleep(Duration::from_secs(10)).await;
        }
    }

    async fn save(&self, db: &Db, oidc: &Oidc) -> Result<(), String> {
        if self.address.is_empty() {
            return Ok(());
        }
        let all = sso::list(db).await.map_err(|e| e.to_string())?;
        let issuer = match all.into_iter().find(|sso| self.is(&sso.issuer)) {
            Some(known) => known.issuer,
            None => find(oidc, &self.address).await.map_err(|e| e.to_string())?,
        };
        let secret = match self.client_secret.trim() {
            "" => vec![],
            secret => oidc.lock(&issuer, secret).ok_or("cannot lock its secret")?,
        };
        let new = sso::Save {
            issuer: &issuer,
            name: self.name.as_deref().unwrap_or("SSO"),
            client_id: self.client_id.trim(),
            client_secret: Some(&secret),
            new_people: self.new_people,
            is_on: true,
        };
        sso::save(db, new).await.map(drop).map_err(|e| e.to_string())
    }

    /// Does the SSO at this address come from here?
    pub fn is(&self, issuer: &str) -> bool {
        !self.address.is_empty() && tidy(&self.address) == tidy(issuer)
    }
}

/// The variables that start with `RAFF__SEARCH__`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    /// Whether it reads what is written in scans and photos.
    pub read_pictures: Option<bool>,
    /// Whether it finds files by what they are about.
    pub meaning: Option<bool>,
}

impl Search {
    pub async fn start(&self, db: &Db) -> Result<(), String> {
        if let Some(is_on) = self.read_pictures {
            reading::turn(db, is_on).await.map_err(|e| e.to_string())?;
        }
        if let Some(is_on) = self.meaning {
            learning::turn(db, is_on).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// People often paste the longer address of the description of an SSO, or they have one slash too
/// many or too few at the end.
pub fn tidy(address: &str) -> &str {
    let address = address.trim().trim_end_matches('/');
    address.trim_end_matches("/.well-known/openid-configuration").trim_end_matches('/')
}
