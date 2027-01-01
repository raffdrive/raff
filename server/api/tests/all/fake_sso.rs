//! A tiny SSO that says whatever a test wants, also lies.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axkit::axum::extract::{Form, State};
use axkit::axum::http::{HeaderMap, StatusCode, header};
use axkit::axum::routing::{get, post};
use axkit::axum::{Json, Router};
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD, Engine};
use openidconnect::core::{CoreEdDsaPrivateSigningKey, CoreJsonWebKeySet, CoreJwsSigningAlgorithm};
use openidconnect::{JsonWebKeyId, PrivateSigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

pub const SECRET: &str = "the secret of Raff";
/// The client ID for a Raff without a secret. The other one is "raff".
pub const PUBLIC: &str = "public";

#[derive(Clone)]
pub struct FakeSso {
    pub address: String,
    /// What it says about whoever comes with this code, and the PKCE question that belongs to it.
    codes: Arc<Mutex<HashMap<String, (Value, String)>>>,
    /// Whoever holds this lets Raff wait for the answer.
    pub slow: Arc<tokio::sync::Mutex<()>>,
}

/// Every number makes another key.
fn key(number: u8) -> CoreEdDsaPrivateSigningKey {
    // How such a key looks in a file: a few fixed bytes, then the 32 secret ones.
    let fixed = b"\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20";
    let file = BASE64_STANDARD.encode([fixed.as_slice(), &[number; 32]].concat());
    let file = format!("-----BEGIN PRIVATE KEY-----\n{file}\n-----END PRIVATE KEY-----\n");
    CoreEdDsaPrivateSigningKey::from_ed25519_pem(&file, Some(JsonWebKeyId::new("1".into())))
        .unwrap()
}

impl FakeSso {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let fake = Self { address, codes: Arc::default(), slow: Arc::default() };
        let answers = Router::new()
            .route("/.well-known/openid-configuration", get(Self::about))
            .route("/keys", get(Self::keys))
            .route("/token", post(Self::token))
            .route("/me", get(async || Json(json!({ "sub": "quiet", "email": "quiet@sso" }))))
            .with_state(fake.clone());
        tokio::spawn(async { axkit::axum::serve(listener, answers).await });
        fake
    }

    /// Somebody logs in here. `question` is the address that Raff sent them to. Gives the query
    /// they bring back to Raff. `lie` can change what the SSO says about them.
    pub fn log_in(&self, question: &Value, subject: &str, lie: Value) -> String {
        let question = question["url"].as_str().unwrap();
        assert!(question.starts_with(&format!("{}/login?", self.address)), "{question}");
        let question = openidconnect::url::Url::parse(question).unwrap();
        let asked: HashMap<_, _> = question.query_pairs().into_owned().collect();
        assert_eq!(asked["redirect_uri"], "https://files.example.com/api/sso/callback");
        assert_eq!(asked["code_challenge_method"], "S256");
        assert_eq!(asked["scope"], "openid email profile");

        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let mut says = json!({
            "iss": self.address, "aud": asked["client_id"], "sub": subject, "nonce": asked["nonce"],
            "iat": now, "exp": now + 60, "email": format!("{subject}@example.com"), "name": subject,
        });
        for (name, value) in lie.as_object().into_iter().flatten() {
            says[name] = value.clone();
        }
        let state = &asked["state"];
        let answer = (says, asked["code_challenge"].clone());
        self.codes.lock().unwrap().insert(format!("code-{state}"), answer);
        format!("state={state}&code=code-{state}")
    }

    async fn about(State(fake): State<Self>) -> Json<Value> {
        let at = |path| format!("{}{path}", fake.address);
        Json(json!({
            "issuer": fake.address,
            "authorization_endpoint": at("/login"),
            "token_endpoint": at("/token"),
            "userinfo_endpoint": at("/me"),
            "jwks_uri": at("/keys"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["EdDSA"],
        }))
    }

    async fn keys() -> Json<CoreJsonWebKeySet> {
        Json(CoreJsonWebKeySet::new(vec![key(1).as_verification_key()]))
    }

    async fn token(
        State(fake): State<Self>,
        headers: HeaderMap,
        Form(form): Form<HashMap<String, String>>,
    ) -> (StatusCode, Json<Value>) {
        drop(fake.slow.lock().await);
        let refused = (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_grant" })));
        let Some((mut says, question)) = fake.codes.lock().unwrap().remove(&form["code"]) else {
            return refused;
        };
        let password = BASE64_STANDARD.encode(format!("raff:{}", SECRET.replace(' ', "+")));
        let verifier = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
        let is_raff = match headers.get(header::AUTHORIZATION) {
            Some(sent) => *sent == format!("Basic {password}"),
            None => form["client_id"] == PUBLIC && !form.contains_key("client_secret"),
        };
        if !is_raff || verifier != question {
            return refused;
        }
        let with = says["key"].as_u64().map_or(1, |key| key as u8);
        let kind = says["alg"].as_str().unwrap_or("EdDSA").to_owned();
        for name in ["key", "alg"] {
            says.as_object_mut().unwrap().remove(name);
        }
        let encode = |part: &Value| BASE64_URL_SAFE_NO_PAD.encode(part.to_string());
        let token = format!("{}.{}", encode(&json!({ "alg": kind, "kid": "1" })), encode(&says));
        let signed = key(with).sign(&CoreJwsSigningAlgorithm::EdDsa, token.as_bytes()).unwrap();
        let signed = if kind == "none" { vec![] } else { signed };
        let token = format!("{token}.{}", BASE64_URL_SAFE_NO_PAD.encode(signed));
        let answer = json!({ "access_token": "x", "token_type": "Bearer", "id_token": token });
        (StatusCode::OK, Json(answer))
    }
}
