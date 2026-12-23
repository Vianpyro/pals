//! Sessions opened by a sign-in, stored in PostgreSQL (ADR-0017)

use std::error::Error;

use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, StatusCode, header, request::Parts},
};
use contracts::{AccountId, ProviderSlug};
use sqlx::PgPool;

use super::{AppState, accounts::IdentityKey};

pub(super) const COOKIE: &str = "__Host-session";

// __Host- forbids Domain and requires Secure and Path=/, so the cookie never leaves this exact host
pub(super) fn cookie(token: &str) -> String {
    format!("{COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Lax")
}

// The token is 128 bits from the system's CSPRNG, written as 32 hexadecimal digits
pub(super) async fn open(pool: &PgPool, identity: &IdentityKey) -> Result<String, Box<dyn Error>> {
    let mut random = [0; 16];
    getrandom::fill(&mut random)?;
    let token = format!("{:032x}", u128::from_ne_bytes(random));

    // Only the token's hash is stored, so the table or a backup of it opens no session
    let opened = sqlx::query!(
        r#"
            INSERT INTO sessions (token_hash, provider, subject)
            SELECT sha256($1), slug, $3 FROM identity_providers WHERE slug = $2 AND retired_at IS NULL
        "#,
        token.as_bytes(),
        identity.provider.as_str(),
        identity.subject.as_str()
    )
    .execute(pool)
    .await?;
    if opened.rows_affected() == 0 {
        return Err(format!("{} is retired", identity.provider.as_str()).into());
    }
    Ok(token)
}

pub(super) async fn close(pool: &PgPool, token: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM sessions WHERE token_hash = sha256($1)",
        token.as_bytes()
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Forgets the sessions that no longer open anything
pub(super) async fn purge(pool: &PgPool) -> sqlx::Result<u64> {
    let purged = sqlx::query!("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}

pub(super) fn token(headers: &HeaderMap) -> Option<&str> {
    read_cookie(headers, COOKIE)
}

pub(super) fn read_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|cookies| cookies.split("; "))
        .find_map(|cookie| cookie.strip_prefix(name)?.strip_prefix('='))
}

pub(super) async fn account(pool: &PgPool, token: &str) -> sqlx::Result<Option<AccountId>> {
    let account = sqlx::query_scalar!(
        r#"SELECT account AS "account!" FROM live_sessions WHERE token_hash = sha256($1)"#,
        token.as_bytes(),
    )
    .fetch_optional(pool)
    .await?;
    Ok(account.map(AccountId::from))
}

/// The signed-in session; a route that takes it refuses requests without a live one
pub(super) struct Session {
    pub(super) account: AccountId,
    pub(super) token: String,
}

impl FromRequestParts<AppState> for Session {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = token(&parts.headers).ok_or(StatusCode::UNAUTHORIZED)?;
        match account(&state.pool, token).await {
            Ok(Some(account)) => Ok(Session {
                account,
                token: token.to_owned(),
            }),
            Ok(None) => Err(StatusCode::UNAUTHORIZED),
            Err(error) => {
                eprintln!("api: session: {error}");
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }
}

/// The signed-in account, for a route that needs nothing else of its session
pub(super) struct Account(pub(super) AccountId);

impl FromRequestParts<AppState> for Account {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let session = Session::from_request_parts(parts, state).await?;
        Ok(Account(session.account))
    }
}

/// Ends every session of the account this identity names, whichever of its identity opened them
pub(super) async fn revoke_account(
    pool: &PgPool,
    identity: &IdentityKey,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar!(
        r#"
            WITH target AS (
                SELECT account FROM identities WHERE provider = $1 AND subject = $2
            ), revoked AS (
                DELETE FROM sessions s USING identities i, target t
                WHERE (i.provider, i.subject) = (s.provider, s.subject) AND i.account = t.account
                RETURNING 1
            )
            SELECT (SELECT count(*) FROM revoked) AS "sessions!" FROM target
        "#,
        identity.provider.as_str(),
        identity.subject.as_str()
    )
    .fetch_optional(pool)
    .await
}

/// Ends every session opened through a provider
pub(super) async fn revoke_provider(
    pool: &PgPool,
    provider: &ProviderSlug,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar!(
        r#"
            WITH revoked AS (DELETE FROM sessions WHERE provider = $1 RETURNING 1)
            SELECT (SELECT count(*) FROM revoked) AS "sessions!" FROM identity_providers WHERE slug = $1
        "#,
        provider.as_str()
    )
    .fetch_optional(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        accounts::IdentityKey,
        fixtures::{self, key},
    };
    use contracts::Subject;

    // A second identity for the account, at an OpenID provider
    async fn dex(pool: &PgPool, account: AccountId) -> IdentityKey {
        sqlx::query("INSERT INTO identity_providers VALUES ('dex', 'oidc', 'https://dex.invalid') ON CONFLICT DO NOTHING")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO identities (provider, protocol, subject, account) VALUES ('dex', 'oidc', 'Cg1', $1)")
            .bind(account.uuid())
            .execute(pool)
            .await
            .unwrap();
        IdentityKey {
            provider: "dex".parse().unwrap(),
            subject: Subject::Oidc("Cg1".parse().unwrap()),
        }
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn purge_keeps_live_sessions(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let live = open(&pool, &key("etudiant1")).await.unwrap();
        sqlx::query(
            "INSERT INTO sessions (token_hash, provider, subject, opened_at, expires_at) VALUES (sha256('old'), 'dev', 'etudiant1', now() - interval '13 hours', now() - interval '1 hour')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let api = fixtures::as_api(&pool).await;
        assert_eq!(purge(&api).await.unwrap(), 1);
        assert_eq!(purge(&api).await.unwrap(), 0);
        assert_eq!(account(&pool, &live).await.unwrap(), Some(student));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn session_is_found_by_its_token(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let api = fixtures::as_api(&pool).await;
        let token = open(&api, &key("etudiant1")).await.unwrap();
        assert_eq!(account(&api, &token).await.unwrap(), Some(student));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn session_reads_its_identity(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let token = open(&pool, &dex(&pool, student).await).await.unwrap();
        assert_eq!(account(&pool, &token).await.unwrap(), Some(student));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_identity_opens_nothing(pool: PgPool) {
        fixtures::provider(&pool).await;
        assert!(open(&pool, &key("nobody")).await.is_err());
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_token_has_no_session(pool: PgPool) {
        fixtures::token(&pool, "etudiant1").await;
        let account = account(&pool, &"0".repeat(32)).await.unwrap();
        assert_eq!(account, None);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn each_session_has_its_own_token(pool: PgPool) {
        let first = fixtures::token(&pool, "etudiant1").await;
        let second = fixtures::token(&pool, "etudiant1").await;
        assert_ne!(first, second);
        assert_eq!(first.len(), 32);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn deleted_account_has_no_session(pool: PgPool) {
        let token = fixtures::token(&pool, "etudiant1").await;
        sqlx::query("DELETE FROM accounts")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(account(&pool, &token).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn revoke_ends_every_identity(pool: PgPool) {
        let alice = fixtures::account(&pool, "alice").await;
        let directory = fixtures::token(&pool, "alice").await;
        let openid = open(&pool, &dex(&pool, alice).await).await.unwrap();
        let bob = fixtures::token(&pool, "bob").await;
        let api = fixtures::as_api(&pool).await;

        assert_eq!(revoke_account(&api, &key("alice")).await.unwrap(), Some(2));
        assert_eq!(account(&api, &directory).await.unwrap(), None);
        assert_eq!(account(&api, &openid).await.unwrap(), None);
        assert!(account(&api, &bob).await.unwrap().is_some());
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn revoke_unknown_identity(pool: PgPool) {
        fixtures::token(&pool, "alice").await;
        let api = fixtures::as_api(&pool).await;
        assert_eq!(revoke_account(&api, &key("nobody")).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn revoke_ends_one_provider(pool: PgPool) {
        let alice = fixtures::account(&pool, "alice").await;
        let directory = fixtures::token(&pool, "alice").await;
        let openid = open(&pool, &dex(&pool, alice).await).await.unwrap();
        let api = fixtures::as_api(&pool).await;

        let dex = "dex".parse().unwrap();
        assert_eq!(revoke_provider(&api, &dex).await.unwrap(), Some(1));
        assert_eq!(account(&api, &openid).await.unwrap(), None);
        assert_eq!(account(&api, &directory).await.unwrap(), Some(alice));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn revoke_unknown_provider(pool: PgPool) {
        fixtures::token(&pool, "alice").await;
        let api = fixtures::as_api(&pool).await;
        let nowhere = "nowhere".parse().unwrap();
        assert_eq!(revoke_provider(&api, &nowhere).await.unwrap(), None);
    }
}
