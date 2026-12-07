//! Roles held in a space, read from PostgreSQL on every access (ADR-0012)

use contracts::{AccountId, Id};
use sqlx::PgPool;

pub(super) async fn course(
    pool: &PgPool,
    space: &Id,
    account: AccountId,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!(
        r#"
            SELECT spaces.course::text AS "course!"
            FROM offering_roles
            JOIN spaces ON spaces.id = offering_roles.space
            WHERE offering_roles.space = $1::text AND offering_roles.account = $2
        "#,
        space.as_str(),
        account.uuid()
    )
    .fetch_optional(pool)
    .await
}
