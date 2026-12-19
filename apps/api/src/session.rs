//! Sessions opened by a sign-in, stored in PostgreSQL (ADR-0017)

use std::error::Error;

use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, StatusCode, header, request::Parts},
};
use contracts::AccountId;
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
    sqlx::query!(
        "INSERT INTO sessions (token_hash, provider, subject) VALUES (sha256($1), $2, $3)",
        token.as_bytes(),
        identity.provider.as_str(),
        identity.subject.as_str()
    )
    .execute(pool)
    .await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        accounts::IdentityKey,
        fixtures::{self, key},
    };
    use contracts::Subject;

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
        sqlx::query("INSERT INTO identity_providers VALUES ('dex', 'oidc', 'https://dex.invalid')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO identities (provider, protocol, subject, account) VALUES ('dex', 'oidc', 'Cg1', $1)")
            .bind(student.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let dex = IdentityKey {
            provider: "dex".parse().unwrap(),
            subject: Subject::Oidc("Cg1".parse().unwrap()),
        };
        let token = open(&pool, &dex).await.unwrap();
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
}
