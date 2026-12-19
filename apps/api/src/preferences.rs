//! A person's interface preferences, kept on their account and copied into a cookie that the page
//! reads before its first paint (ADR-0055)

use axum::{
    Json,
    extract::State,
    http::{HeaderName, StatusCode, header},
};
use contracts::{AccountId, Preferences, ThemePreference};
use sqlx::PgPool;

use super::{runs::internal_error, session::Account};

const COOKIE: &str = "__Host-theme";

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "theme_preference", rename_all = "lowercase")]
pub(super) enum Theme {
    System,
    Light,
    Dark,
}

impl From<Theme> for ThemePreference {
    fn from(theme: Theme) -> Self {
        match theme {
            Theme::System => Self::System,
            Theme::Light => Self::Light,
            Theme::Dark => Self::Dark,
        }
    }
}

impl From<ThemePreference> for Theme {
    fn from(theme: ThemePreference) -> Self {
        match theme {
            ThemePreference::System => Self::System,
            ThemePreference::Light => Self::Light,
            ThemePreference::Dark => Self::Dark,
        }
    }
}

// Not HttpOnly, because the page's script reads it before the first paint
pub(super) fn cookie(theme: Theme) -> String {
    let value = match theme {
        Theme::System => "system",
        Theme::Light => "light",
        Theme::Dark => "dark",
    };
    format!("{COOKIE}={value}; Path=/; Secure; SameSite=Lax")
}

pub(super) fn cleared() -> String {
    format!("{COOKIE}=; Path=/; Secure; SameSite=Lax; Max-Age=0")
}

pub(super) async fn theme(pool: &PgPool, account: AccountId) -> sqlx::Result<Theme> {
    sqlx::query_scalar!(
        r#"SELECT theme AS "theme: Theme" FROM accounts WHERE id = $1"#,
        account.uuid()
    )
    .fetch_one(pool)
    .await
}

pub(super) async fn preferences(
    Account(account): Account,
    State(pool): State<PgPool>,
) -> Result<([(HeaderName, String); 1], Json<Preferences>), StatusCode> {
    let theme = theme(&pool, account)
        .await
        .map_err(|error| internal_error("preferences", error))?;
    let preferences = Preferences {
        theme: theme.into(),
    };
    Ok(([(header::SET_COOKIE, cookie(theme))], Json(preferences)))
}

pub(super) async fn choose_theme(
    Account(account): Account,
    State(pool): State<PgPool>,
    Json(chosen): Json<ThemePreference>,
) -> Result<(StatusCode, [(HeaderName, String); 1]), StatusCode> {
    let theme = Theme::from(chosen);
    sqlx::query!(
        "UPDATE accounts SET theme = $1 WHERE id = $2",
        theme as Theme,
        account.uuid()
    )
    .execute(&pool)
    .await
    .map_err(|error| internal_error("theme", error))?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cookie(theme))],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{directory::Directory, fixtures::account, notify, session};
    use axum::{
        body::{self, Body},
        http::{Method, Request},
    };
    use std::path::PathBuf;
    use tower::ServiceExt;

    struct Answer {
        status: StatusCode,
        cookie: Option<String>,
        body: String,
    }

    async fn call(
        pool: &PgPool,
        method: Method,
        path: &str,
        who: Option<&str>,
        body: &str,
    ) -> Answer {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(person) = who {
            let token = session::open(pool, account(pool, person).await)
                .await
                .unwrap();
            request = request.header(header::COOKIE, format!("{}={token}", session::COOKIE));
        }
        let router = crate::app(
            pool.clone(),
            crate::fixtures::ldap_only(Some(Directory::unreachable())),
            PathBuf::new(),
            notify::channel(),
        );
        let response = router
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .map(|value| value.to_str().unwrap().to_owned());
        let body = body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        Answer {
            status,
            cookie,
            body: String::from_utf8(body.to_vec()).unwrap(),
        }
    }

    async fn read(pool: &PgPool, person: &str) -> Answer {
        call(pool, Method::GET, "/preferences", Some(person), "").await
    }

    async fn choose(pool: &PgPool, person: &str, theme: &str) -> Answer {
        call(pool, Method::PUT, "/preferences/theme", Some(person), theme).await
    }

    #[test]
    fn cookie_carries_theme() {
        assert_eq!(
            cookie(Theme::Dark),
            "__Host-theme=dark; Path=/; Secure; SameSite=Lax"
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn new_account_follows_system(pool: PgPool) {
        let answer = read(&pool, "etudiant1").await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body, r#"{"theme":"system"}"#);
        assert_eq!(answer.cookie, Some(cookie(Theme::System)));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn chosen_theme_is_kept(pool: PgPool) {
        let answer = choose(&pool, "etudiant1", r#""dark""#).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT);
        assert_eq!(answer.cookie, Some(cookie(Theme::Dark)));
        assert_eq!(read(&pool, "etudiant1").await.body, r#"{"theme":"dark"}"#);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn other_theme_is_refused(pool: PgPool) {
        let answer = choose(&pool, "etudiant1", r#""blue""#).await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer.cookie, None);
        assert_eq!(read(&pool, "etudiant1").await.body, r#"{"theme":"system"}"#);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn choice_stays_per_account(pool: PgPool) {
        choose(&pool, "etudiant1", r#""light""#).await;
        assert_eq!(read(&pool, "etudiant2").await.body, r#"{"theme":"system"}"#);
    }

    #[tokio::test]
    async fn theme_needs_session() {
        let pool = PgPool::connect_lazy("postgres://unused").unwrap();
        for method in [Method::GET, Method::PUT] {
            let path = if method == Method::GET {
                "/preferences"
            } else {
                "/preferences/theme"
            };
            let answer = call(&pool, method, path, None, r#""dark""#).await;
            assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
            assert_eq!(answer.cookie, None);
        }
    }
}
