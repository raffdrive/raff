//! Talks to an SSO, in the language that all of them share: OpenID Connect.

use std::error::Error;
use std::iter::successors;
use std::time::Duration;

use openidconnect::core::{
    CoreAuthPrompt, CoreAuthenticationFlow, CoreClient, CoreClientAuthMethod, CoreProviderMetadata,
    CoreUserInfoClaims,
};
use openidconnect::{
    AuthType, AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet,
    EndpointNotSet, EndpointSet, IssuerUrl, Nonce, OAuth2TokenResponse, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
};
use raff_core::vault::Vault;
use raff_db::sso::Provider;
use reqwest::redirect;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// Where every SSO sends people back to.
pub const CALLBACK: &str = "/api/sso/callback";

#[derive(Clone)]
pub struct Oidc {
    http: reqwest::Client,
    vault: Vault,
}

/// What we have to remember while somebody is at the SSO.
#[derive(Serialize, Deserialize)]
pub struct Trip {
    /// When they left, in seconds since 1970.
    started: i64,
    /// We asked for a new login, even if the SSO still knows them.
    again: bool,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
}

/// Who came back, as the SSO says.
pub struct Visitor {
    /// Their permanent ID at the SSO.
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
    /// They really logged in at the SSO, and it did not just remember them. If it does not say when
    /// that was, it still has to do what we asked for.
    pub just_proved_it: bool,
}

/// What went wrong, with every cause. For the log and for admins.
#[derive(Debug)]
pub struct Trouble(pub String);

impl<E: Error + 'static> From<E> for Trouble {
    fn from(error: E) -> Self {
        let causes = successors(Some(&error as &dyn Error), |&e| e.source());
        Self(causes.map(ToString::to_string).collect::<Vec<_>>().join(": "))
    }
}

fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

impl Oidc {
    pub fn new(vault: Vault) -> reqwest::Result<Self> {
        // The library asks for this: an answer that sends us somewhere else is never right here.
        let http = reqwest::Client::builder().redirect(redirect::Policy::none());
        Ok(Self { http: http.timeout(Duration::from_secs(10)).build()?, vault })
    }

    /// Our password at this SSO, ready for the database.
    pub fn lock(&self, issuer: &str, secret: &str) -> Option<Vec<u8>> {
        self.vault.lock(&format!("sso {issuer}"), secret)
    }

    /// Asks the SSO how it works. Always fresh, so nobody has to do anything when its keys change.
    pub async fn about(&self, issuer: &str) -> Result<CoreProviderMetadata, Trouble> {
        let issuer = IssuerUrl::new(issuer.into())?;
        Ok(CoreProviderMetadata::discover_async(issuer, &self.http).await?)
    }

    async fn client(&self, sso: &Provider, address: &str) -> Result<Client, Trouble> {
        let about = self.about(&sso.issuer).await?;
        let secret = self.vault.unlock(&format!("sso {}", sso.issuer), &sso.client_secret);
        let secret = secret.ok_or_else(|| Trouble("its secret needs to be typed again".into()))?;
        let ways = about.token_endpoint_auth_methods_supported().cloned().unwrap_or_default();
        let only_post = ways.contains(&CoreClientAuthMethod::ClientSecretPost)
            && !ways.contains(&CoreClientAuthMethod::ClientSecretBasic);
        let (id, secret) = (ClientId::new(sso.client_id.clone()), ClientSecret::new(secret));
        Ok(CoreClient::from_provider_metadata(about, id, Some(secret))
            .set_redirect_uri(RedirectUrl::new(format!("{address}{CALLBACK}"))?)
            .set_auth_type(if only_post { AuthType::RequestBody } else { AuthType::BasicAuth }))
    }

    /// Where the person logs in, and what to remember until they are back. `address` is where people
    /// reach Raff. With `again` they have to log in even if the SSO still knows them.
    pub async fn leave(
        &self,
        sso: &Provider,
        address: &str,
        state: String,
        again: bool,
    ) -> Result<(String, Trip), Trouble> {
        let client = self.client(sso, address).await?;
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let flow = CoreAuthenticationFlow::AuthorizationCode;
        let mut request = client
            .authorize_url(flow, || CsrfToken::new(state), Nonce::new_random)
            .add_scopes(["email", "profile"].map(|scope| Scope::new(scope.into())))
            .set_pkce_challenge(challenge);
        if again {
            // Most SSOs know the first, and with the second they have to say when it was.
            request = request.add_prompt(CoreAuthPrompt::Login).set_max_age(Duration::ZERO);
        }
        let (url, _, nonce) = request.url();
        Ok((url.into(), Trip { started: now(), again, nonce, verifier }))
    }

    /// Trades the code they brought back for who they are. The library checks who signed the answer,
    /// that it is for us, still valid, and belongs to this very trip.
    pub async fn come_back(
        &self,
        sso: &Provider,
        address: &str,
        trip: Trip,
        code: String,
    ) -> Result<Visitor, Trouble> {
        let client = self.client(sso, address).await?;
        let answer = client.exchange_code(AuthorizationCode::new(code))?;
        let answer = answer.set_pkce_verifier(trip.verifier).request_async(&self.http).await?;
        let id = answer.id_token().ok_or_else(|| Trouble("it sent no ID token".into()))?;
        let claims = id.claims(&client.id_token_verifier(), &trip.nonce)?;

        let mut name = claims.name().and_then(|name| name.get(None)).cloned();
        let mut email = claims.email().cloned();
        let mut is_checked = claims.email_verified();
        let more = client.user_info(answer.access_token().clone(), Some(claims.subject().clone()));
        if let (true, Ok(more)) = (name.is_none() || email.is_none(), more) {
            let more: Result<CoreUserInfoClaims, _> = more.request_async(&self.http).await;
            match more {
                Ok(more) => {
                    name = name.or_else(|| more.name()?.get(None).cloned());
                    email = email.or_else(|| more.email().cloned());
                    is_checked = is_checked.or(more.email_verified());
                }
                // Only somebody new needs an email, so everybody else still gets in.
                Err(error) => tracing::warn!(sso = sso.name, trouble = Trouble::from(error).0),
            }
        }
        Ok(Visitor {
            subject: claims.subject().to_string(),
            name: name.map(|name| name.to_string()),
            // Without this, somebody could type the email of their boss at the SSO.
            email: email.filter(|_| is_checked != Some(false)).map(|email| email.to_string()),
            just_proved_it: claims
                .auth_time()
                .map_or(trip.again, |at| at.timestamp() > trip.started - 60),
        })
    }
}
