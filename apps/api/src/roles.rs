//! Roles held in a space, read from PostgreSQL on every access (ADR-0012)

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use contracts::{AccountId, Id};
use sqlx::PgPool;

use super::{runs::internal_error, session::Session, spaces::Capability};

/// The space's course, if the account holds `capability` there; its owner holds every one
pub(super) async fn course(
    pool: &PgPool,
    space: &Id,
    account: AccountId,
    capability: Capability,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!(
        r#"
            SELECT course::text AS "course!"
            FROM spaces
            WHERE id = $1::text AND holds (id, $2, $3)
        "#,
        space.as_str(),
        account.uuid(),
        capability as Capability
    )
    .fetch_optional(pool)
    .await
}

/// What the session may do in the space, in catalog order. The page shows only what it allows (ADR-0049)
pub(super) async fn capabilities(
    session: Session,
    State(pool): State<PgPool>,
    Path(space): Path<Id>,
) -> Result<Json<Vec<contracts::Capability>>, StatusCode> {
    let held = sqlx::query_scalar!(
        r#"
            SELECT capability AS "capability!: Capability"
            FROM unnest(enum_range(NULL::capability)) AS capability
            WHERE holds($1, $2, capability)
            ORDER BY capability
        "#,
        space.as_str(),
        session.account.uuid()
    )
    .fetch_all(&pool)
    .await
    .map_err(|error| internal_error("capabilities", error))?;
    Ok(Json(held.into_iter().map(Into::into).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{directory::Directory, fixtures::account, notify, session};
    use axum::{
        body::{self, Body},
        http::{Request, header},
    };
    use std::path::PathBuf;
    use tower::ServiceExt;

    async fn held(pool: &PgPool, account: AccountId) -> (StatusCode, String) {
        let token = session::open(pool, account).await.unwrap();
        let request = Request::get("/spaces/log200/capabilities")
            .header(header::COOKIE, format!("{}={token}", session::COOKIE))
            .body(Body::empty())
            .unwrap();
        let router = crate::app(
            pool.clone(),
            crate::fixtures::ldap_only(Some(Directory::unreachable())),
            PathBuf::new(),
            notify::channel(),
        );
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let body = body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn member(pool: &PgPool, space: &str, person: &str, role: &str) -> AccountId {
        let person = account(pool, person).await;
        sqlx::query("INSERT INTO member_roles VALUES ($1, $2, $3)")
            .bind(space)
            .bind(person.uuid())
            .bind(role)
            .execute(pool)
            .await
            .unwrap();
        person
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn member_holds_its_roles(pool: PgPool) {
        let tina = member(&pool, "log200", "tina", "ta").await;
        assert_eq!(
            held(&pool, tina).await,
            (StatusCode::OK, r#"["run","view_results"]"#.to_owned())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn owner_holds_every_capability(pool: PgPool) {
        let owner: uuid::Uuid = sqlx::query_scalar("SELECT owner FROM spaces WHERE id = 'log200'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            held(&pool, owner.into()).await,
            (
                StatusCode::OK,
                [
                    r#"["run","view_results","view_private_content","view_accommodations""#,
                    r#""manage_accommodations","manage_schedules","manage_sources""#,
                    r#""manage_members","manage_roles","rejudge","all_groups"]"#,
                ]
                .join(",")
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn role_elsewhere_holds_nothing(pool: PgPool) {
        let alice = member(&pool, "log121", "alice", "student").await;
        assert_eq!(held(&pool, alice).await, (StatusCode::OK, "[]".to_owned()));
    }
}
