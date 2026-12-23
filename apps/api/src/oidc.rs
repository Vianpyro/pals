//! Sign-in through an OpenID provider: the authorization code flow with PKCE and a nonce (ADR-0057)

use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    time::{Duration, Instant},
};

use contracts::{ProviderLabel, ProviderSlug, SignInFailure, SignInProvider, Subject};
use openidconnect::{
    AsyncHttpClient, AuthorizationCode, ClientId, ClientSecret, CsrfToken, HttpClientError,
    HttpRequest, HttpResponse, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl,
    Scope, TokenResponse,
    core::{
        CoreAuthenticationFlow, CoreClient, CoreIdTokenClaims, CoreJsonWebKeySet,
        CoreProviderMetadata,
    },
};
use serde::Deserialize;
use sqlx::PgPool;
use tokio::sync::RwLock;

use super::{
    accounts::{AccountPolicy, Admission, EmailTrust, IdentityKey, Profile, VerifiedIdentity},
    providers::{ConfigError, read_secret},
    tls,
};

// Discovery is fetched again daily; keys at most once a minute, when a token names an unknown one
const DISCOVERY_AGE: Duration = Duration::from_hours(24);
const KEYS_AGE: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(10);

/// One [[oidc]] table of identity.toml
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OidcConfig {
    slug: ProviderSlug,
    label: ProviderLabel,
    // Exactly as the provider's discovery document names itself
    issuer: String,
    client_id: String,
    client_secret_file: PathBuf,
    // As registered at the provider: https://<server>/api/sessions/oidc/<slug>/callback
    redirect_url: String,
    // The only CA trusted for this provider; without it, the system's
    ca_file: Option<PathBuf>,
    accounts: AccountPolicy,
    emails: EmailTrust,
}

pub(super) struct OidcProvider {
    slug: ProviderSlug,
    label: ProviderLabel,
    issuer: IssuerUrl,
    client_id: ClientId,
    client_secret: ClientSecret,
    redirect: RedirectUrl,
    http: Http,
    admission: Admission,
    discovered: RwLock<Option<Discovered>>,
}

#[derive(Clone)]
struct Discovered {
    metadata: CoreProviderMetadata,
    at: Instant,
    keys_at: Instant,
}

/// Why an OpenID sign-in opened no session, as the sign-in page tells it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OidcError {
    // The provider said no, or sent what does not verify
    Refused,
    // No attempt matches: replayed, from another tab, or older than ten minutes
    Expired,
    Unavailable,
    // Vouched for, but the host opens no account to people no roster names
    NotEnrolled,
}

impl OidcError {
    pub(super) fn failure(self) -> SignInFailure {
        match self {
            Self::Refused => SignInFailure::Refused,
            Self::Expired => SignInFailure::Expired,
            Self::Unavailable => SignInFailure::Unavailable,
            Self::NotEnrolled => SignInFailure::NotEnrolled,
        }
    }
}

impl From<sqlx::Error> for OidcError {
    fn from(error: sqlx::Error) -> Self {
        eprintln!("api: OpenID sign-in: {error}");
        Self::Unavailable
    }
}

pub(super) const COOKIE: &str = "__Host-oidc";

// Ten minutes, as long as the attempt; Lax, so the provider's redirect back carries it
pub(super) fn cookie(state: &str) -> String {
    format!("{COOKIE}={state}; Max-Age=600; Path=/; Secure; HttpOnly; SameSite=Lax")
}

pub(super) fn cleared() -> String {
    format!("{COOKIE}=; Max-Age=0; Path=/; Secure; HttpOnly; SameSite=Lax")
}

/// Forgets the sign-ins nobody came back from
pub(super) async fn purge(pool: &PgPool) -> sqlx::Result<u64> {
    let purged = sqlx::query!("DELETE FROM sign_in_attempts WHERE expires_at <= now()")
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}

/// Where the page goes back after signing in. Only a path of this origin, so never an open redirect
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReturnPath(String);

impl ReturnPath {
    pub(super) fn new(path: Option<&str>) -> Self {
        let local = path.filter(|path| {
            path.starts_with('/')
                && !path.starts_with("//")
                && !path.starts_with("/\\")
                && path.len() <= 2048
                && path.bytes().all(|b| b.is_ascii_graphic())
        });
        Self(local.unwrap_or("/").to_owned())
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A sign-in sent to the provider, with where the browser goes and the state its cookie keeps
pub(super) struct Started {
    pub(super) authorize: String,
    pub(super) state: String,
}

impl OidcProvider {
    pub(super) fn new(config: OidcConfig) -> Result<Self, ConfigError> {
        let https = |url: &str| url.starts_with("https://");
        if !https(&config.issuer) {
            return Err(ConfigError::NotHttps(config.issuer));
        }
        let callback = format!("/api/sessions/oidc/{}/callback", config.slug.as_str());
        if !https(&config.redirect_url) || !config.redirect_url.ends_with(&callback) {
            return Err(ConfigError::Redirect {
                url: config.redirect_url,
                expected: callback,
            });
        }
        let issuer = IssuerUrl::new(config.issuer.clone())
            .map_err(|_| ConfigError::NotHttps(config.issuer))?;
        let redirect =
            RedirectUrl::new(config.redirect_url.clone()).map_err(|_| ConfigError::Redirect {
                url: config.redirect_url,
                expected: callback,
            })?;
        Ok(Self {
            client_secret: ClientSecret::new(read_secret(&config.client_secret_file)?),
            http: http(config.ca_file)?,
            slug: config.slug,
            label: config.label,
            issuer,
            client_id: ClientId::new(config.client_id),
            admission: Admission {
                accounts: config.accounts,
                emails: config.emails,
            },
            redirect,
            discovered: RwLock::new(None),
        })
    }

    pub(super) fn slug(&self) -> &ProviderSlug {
        &self.slug
    }

    pub(super) fn admission(&self) -> Admission {
        self.admission
    }

    #[cfg(test)]
    pub(super) fn enrolled(mut self) -> Self {
        self.admission.accounts = AccountPolicy::Enrolled;
        self
    }

    pub(super) fn offered(&self) -> SignInProvider {
        SignInProvider {
            slug: self.slug.clone(),
            label: self.label.clone(),
        }
    }

    /// What the slug designates, the issuer as the provider names itself
    pub(super) fn anchor(&self) -> String {
        self.issuer.as_str().to_owned()
    }

    pub(super) async fn start(
        &self,
        pool: &PgPool,
        return_to: &ReturnPath,
    ) -> Result<Started, OidcError> {
        let metadata = self.metadata().await?;
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let client = self.client(metadata);
        let (authorize, state, nonce) = client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("email".to_owned()))
            .add_scope(Scope::new("profile".to_owned()))
            .set_pkce_challenge(challenge)
            .url();

        sqlx::query!(
            r#"
                INSERT INTO sign_in_attempts (state_hash, provider, pkce_verifier, nonce, return_to)
                VALUES (sha256($1), $2, $3, $4, $5)
            "#,
            state.secret().as_bytes(),
            self.slug.as_str(),
            verifier.secret(),
            nonce.secret(),
            return_to.as_str()
        )
        .execute(pool)
        .await?;
        Ok(Started {
            authorize: authorize.into(),
            state: state.secret().clone(),
        })
    }

    /// The identity the provider vouches for, once the browser comes back with its code
    pub(super) async fn finish(
        &self,
        pool: &PgPool,
        state: &str,
        cookie: Option<&str>,
        code: &str,
    ) -> Result<(VerifiedIdentity, ReturnPath), OidcError> {
        // The browser that started must be the one finishing, because a login CSRF carries another state
        if cookie != Some(state) {
            return Err(OidcError::Expired);
        }
        // Taken back before any call to the provider, so a replayed callback finds nothing
        let attempt = sqlx::query!(
            r#"
                DELETE FROM sign_in_attempts
                WHERE state_hash = sha256($1) AND provider = $2
                RETURNING pkce_verifier, nonce, return_to, expires_at > now() AS "live!"
            "#,
            state.as_bytes(),
            self.slug.as_str()
        )
        .fetch_optional(pool)
        .await?
        .filter(|attempt| attempt.live)
        .ok_or(OidcError::Expired)?;

        let metadata = self.metadata().await?;
        let client = self.client(metadata);
        let response = client
            .exchange_code(AuthorizationCode::new(code.to_owned()))
            .map_err(|_| OidcError::Unavailable)?
            .set_pkce_verifier(PkceCodeVerifier::new(attempt.pkce_verifier))
            .request_async(&self.http)
            .await
            .map_err(|error| match error {
                openidconnect::RequestTokenError::ServerResponse(_) => OidcError::Refused,
                _ => OidcError::Unavailable,
            })?;
        // Only the ID token is read; the access token is dropped unused
        let token = response.id_token().ok_or(OidcError::Refused)?;
        let nonce = Nonce::new(attempt.nonce);

        let claims = match token.claims(&client.id_token_verifier(), &nonce) {
            Ok(claims) => claims.clone(),
            Err(openidconnect::ClaimsVerificationError::SignatureVerification(
                openidconnect::SignatureVerificationError::NoMatchingKey,
            )) => {
                let client = self.client(self.refetch_keys().await?);
                token
                    .claims(&client.id_token_verifier(), &nonce)
                    .map_err(|_| OidcError::Refused)?
                    .clone()
            }
            Err(_) => return Err(OidcError::Refused),
        };
        Ok((
            self.identity(&claims)?,
            ReturnPath::new(Some(&attempt.return_to)),
        ))
    }

    fn identity(&self, claims: &CoreIdTokenClaims) -> Result<VerifiedIdentity, OidcError> {
        let subject = claims
            .subject()
            .as_str()
            .parse()
            .map_err(|_| OidcError::Refused)?;
        let name = claims
            .name()
            .and_then(|name| name.get(None))
            .map(|name| name.as_str().to_owned())
            .or_else(|| {
                claims
                    .preferred_username()
                    .map(|name| name.as_str().to_owned())
            });
        // An address the provider has not verified names nobody
        let email = claims
            .email()
            .filter(|_| claims.email_verified() == Some(true))
            .and_then(|email| email.as_str().parse().ok());
        Ok(VerifiedIdentity {
            key: IdentityKey {
                provider: self.slug.clone(),
                subject: Subject::Oidc(subject),
            },
            profile: Profile { name, email },
        })
    }

    fn client(
        &self,
        metadata: CoreProviderMetadata,
    ) -> openidconnect::core::CoreClient<
        openidconnect::EndpointSet,
        openidconnect::EndpointNotSet,
        openidconnect::EndpointNotSet,
        openidconnect::EndpointNotSet,
        openidconnect::EndpointMaybeSet,
        openidconnect::EndpointMaybeSet,
    > {
        CoreClient::from_provider_metadata(
            metadata,
            self.client_id.clone(),
            Some(self.client_secret.clone()),
        )
        .set_redirect_uri(self.redirect.clone())
    }

    async fn metadata(&self) -> Result<CoreProviderMetadata, OidcError> {
        if let Some(discovered) = self.discovered.read().await.as_ref()
            && discovered.at.elapsed() < DISCOVERY_AGE
        {
            return Ok(discovered.metadata.clone());
        }
        let mut discovered = self.discovered.write().await;
        if let Some(fresh) = discovered.as_ref()
            && fresh.at.elapsed() < DISCOVERY_AGE
        {
            return Ok(fresh.metadata.clone());
        }
        match CoreProviderMetadata::discover_async(self.issuer.clone(), &self.http).await {
            Ok(metadata) => {
                let now = Instant::now();
                *discovered = Some(Discovered {
                    metadata: metadata.clone(),
                    at: now,
                    keys_at: now,
                });
                Ok(metadata)
            }
            // If the provider is down for a moment, yesterday's document still verifies today's tokens
            Err(error) => {
                eprintln!("api: discovering {}: {error}", self.slug.as_str());
                discovered
                    .as_ref()
                    .map(|stale| stale.metadata.clone())
                    .ok_or(OidcError::Unavailable)
            }
        }
    }

    // A token signed with a key the cache has not seen means the provider rotated its keys
    async fn refetch_keys(&self) -> Result<CoreProviderMetadata, OidcError> {
        let mut discovered = self.discovered.write().await;
        let current = discovered.as_mut().ok_or(OidcError::Unavailable)?;
        if current.keys_at.elapsed() < KEYS_AGE {
            return Err(OidcError::Refused);
        }
        current.keys_at = Instant::now();
        let keys = CoreJsonWebKeySet::fetch_async(current.metadata.jwks_uri(), &self.http)
            .await
            .map_err(|_| OidcError::Unavailable)?;
        current.metadata = current.metadata.clone().set_jwks(keys);
        Ok(current.metadata.clone())
    }
}

// openidconnect implements AsyncHttpClient only for the reqwest it was built against, not ours
struct Http(reqwest::Client);

impl<'c> AsyncHttpClient<'c> for Http {
    type Error = HttpClientError<reqwest::Error>;
    type Future =
        Pin<Box<dyn Future<Output = Result<HttpResponse, Self::Error>> + Send + Sync + 'c>>;

    fn call(&'c self, request: HttpRequest) -> Self::Future {
        Box::pin(async move {
            let response = self
                .0
                .execute(request.try_into().map_err(Box::new)?)
                .await
                .map_err(Box::new)?;
            let mut builder = openidconnect::http::Response::builder()
                .status(response.status())
                .version(response.version());
            for (name, value) in response.headers() {
                builder = builder.header(name, value);
            }
            Ok(builder.body(response.bytes().await.map_err(Box::new)?.to_vec())?)
        })
    }
}

// Never follows a redirect, because a provider answering with one could send the API anywhere
fn http(ca_file: Option<PathBuf>) -> Result<Http, ConfigError> {
    let tls = match ca_file {
        None => tls::native()?,
        Some(path) => tls::pinned(&path)?,
    };
    reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(TIMEOUT)
        .https_only(true)
        .build()
        .map(Http)
        .map_err(|error| ConfigError::Http(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fixtures, providers::pin};

    #[test]
    fn return_path_stays_on_this_origin() {
        for path in ["/", "/spaces/log200-a26?tab=results", "/a%20b"] {
            assert_eq!(ReturnPath::new(Some(path)).as_str(), path);
        }
        for path in [
            "https://evil.example/",
            "//evil.example",
            "/\\evil.example",
            "evil",
            "/a b",
            "/a\r\nb",
            "",
        ] {
            assert_eq!(ReturnPath::new(Some(path)).as_str(), "/", "{path:?}");
        }
        assert_eq!(ReturnPath::new(None).as_str(), "/");
    }

    // The dev container's Dex from identity.toml, pinned as at startup
    async fn dex(pool: &PgPool) -> OidcProvider {
        let providers = fixtures::providers();
        pin(pool, &providers).await.unwrap();
        providers.oidc.into_iter().next().unwrap()
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn dex_vouches_for_student(pool: PgPool) {
        let dex = dex(&pool).await;
        let back = ReturnPath::new(Some("/spaces/log200-a26"));
        let started = dex.start(&pool, &back).await.unwrap();
        let (code, state) = fixtures::signed_in_at_dex(&started.authorize).await;
        assert_eq!(state, started.state);

        let (identity, return_to) = dex
            .finish(&pool, &state, Some(&state), &code)
            .await
            .unwrap();
        assert_eq!(return_to, back);
        assert_eq!(identity.key.provider.as_str(), "dex");
        assert!(matches!(identity.key.subject, Subject::Oidc(_)));
        let email = identity
            .profile
            .email
            .map(|email| email.as_str().to_owned());
        assert_eq!(email.as_deref(), Some("etudiant3@pals.local"));
        assert_eq!(identity.profile.name.as_deref(), Some("etudiant3"));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn replayed_callback_is_expired(pool: PgPool) {
        let dex = dex(&pool).await;
        let started = dex.start(&pool, &ReturnPath::new(None)).await.unwrap();
        let (code, state) = fixtures::signed_in_at_dex(&started.authorize).await;
        dex.finish(&pool, &state, Some(&state), &code)
            .await
            .unwrap();
        let replayed = dex.finish(&pool, &state, Some(&state), &code).await;
        assert_eq!(replayed.err(), Some(OidcError::Expired));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn other_browser_is_expired(pool: PgPool) {
        let dex = dex(&pool).await;
        let started = dex.start(&pool, &ReturnPath::new(None)).await.unwrap();
        let (code, state) = fixtures::signed_in_at_dex(&started.authorize).await;
        let forged = dex.finish(&pool, &state, None, &code).await;
        assert_eq!(forged.err(), Some(OidcError::Expired));
        let other = dex
            .finish(&pool, &state, Some("another-state"), &code)
            .await;
        assert_eq!(other.err(), Some(OidcError::Expired));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn stolen_code_is_refused(pool: PgPool) {
        let dex = dex(&pool).await;
        let victim = dex.start(&pool, &ReturnPath::new(None)).await.unwrap();
        let (code, _) = fixtures::signed_in_at_dex(&victim.authorize).await;
        let attacker = dex.start(&pool, &ReturnPath::new(None)).await.unwrap();
        let state = attacker.state;
        // The attacker's own state passes, so the provider refuses on the PKCE verifier
        let stolen = dex.finish(&pool, &state, Some(&state), &code).await;
        assert_eq!(stolen.err(), Some(OidcError::Refused));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn purge_keeps_live_attempts(pool: PgPool) {
        fixtures::provider(&pool).await;
        sqlx::query(
            "INSERT INTO sign_in_attempts (state_hash, provider, pkce_verifier, nonce, return_to, expires_at) VALUES (sha256('old'), 'dev', 'v', 'n', '/', now() - interval '1 minute'), (sha256('live'), 'dev', 'v', 'n', '/', now() + interval '1 minute')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let api = fixtures::as_api(&pool).await;
        assert_eq!(purge(&api).await.unwrap(), 1);
        assert_eq!(purge(&api).await.unwrap(), 0);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sign_in_attempts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 1);
    }

    async fn discovered_at(dex: &OidcProvider) -> Instant {
        dex.metadata().await.unwrap();
        dex.discovered.read().await.as_ref().unwrap().at
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn discovery_is_fetched_daily(pool: PgPool) {
        let dex = dex(&pool).await;
        let first = discovered_at(&dex).await;
        assert_eq!(discovered_at(&dex).await, first);
        let yesterday = first - DISCOVERY_AGE;
        dex.discovered.write().await.as_mut().unwrap().at = yesterday;
        assert!(discovered_at(&dex).await > first);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn keys_are_fetched_once_a_minute(pool: PgPool) {
        let dex = dex(&pool).await;
        dex.metadata().await.unwrap();
        assert_eq!(dex.refetch_keys().await.err(), Some(OidcError::Refused));
        let minute_ago = Instant::now() - KEYS_AGE;
        dex.discovered.write().await.as_mut().unwrap().keys_at = minute_ago;
        assert!(dex.refetch_keys().await.is_ok());
        assert_eq!(dex.refetch_keys().await.err(), Some(OidcError::Refused));
    }
}
