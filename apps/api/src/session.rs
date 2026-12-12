//! Sessions opened by a sign-in, stored in PortgreSQL (ADR-0017)

use std::error::Error;

use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, StatusCode, header, request::Parts},
};
use contracts::AccountId;
use sqlx::PgPool;

use super::AppState;

pub(super) const COOKIE: &str = "__Host-session";

// __Host- forbids Domain and requires Secure and Path=/: the cookie never leaves this exact host
pub(super) fn cookie(token: &str) -> String {
    format!("{COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Lax")
}

// The token is 128 bits from the system's CSPRNG, written as 32 hexadecimal digits
pub(super) async fn open(pool: &PgPool, account: AccountId) -> Result<String, Box<dyn Error>> {
    let mut random = [0; 16];
    getrandom::fill(&mut random)?;
    let token = format!("{:032x}", u128::from_ne_bytes(random));

    // Only the token's hash is stored: reading the table, or a backup of it, opens no session
    sqlx::query!(
        "INSERT INTO sessions (token_hash, account) VALUES (sha256($1), $2)",
        token.as_bytes(),
        account.uuid()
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
        "SELECT account FROM sessions WHERE token_hash = sha256($1) AND expires_at > now()",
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
    use crate::fixtures;

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn purge_keeps_live_sessions(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let live = open(&pool, student).await.unwrap();
        sqlx::query(
            "INSERT INTO sessions (token_hash, account, opened_at, expires_at) VALUES (sha256('old'), $1, now() - interval '13 hours', now() - interval '1 hour')",
        )
        .bind(student.uuid())
        .execute(&pool)
        .await
        .unwrap();
        let api = fixtures::as_api(&pool).await;
        assert_eq!(purge(&api).await.unwrap(), 1);
        assert_eq!(account(&pool, &live).await.unwrap(), Some(student));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn session_is_found_by_its_token(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let token = open(&pool, student).await.unwrap();
        assert_eq!(account(&pool, &token).await.unwrap(), Some(student));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_token_has_no_session(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        open(&pool, student).await.unwrap();
        let account = account(&pool, &"0".repeat(32)).await.unwrap();
        assert_eq!(account, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn each_session_has_its_own_token(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let first = open(&pool, student).await.unwrap();
        let second = open(&pool, student).await.unwrap();
        assert_ne!(first, second);
        assert_eq!(first.len(), 32);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn deleted_account_has_no_session(pool: PgPool) {
        let student = fixtures::account(&pool, "etudiant1").await;
        let token = open(&pool, student).await.unwrap();
        sqlx::query("DELETE FROM accounts")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(account(&pool, &token).await.unwrap(), None);
    }
}
