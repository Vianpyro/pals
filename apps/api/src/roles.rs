//! Roles held in a space, read from PostgreSQL on every access (ADR-0012)

use contracts::{AccountId, Id};
use sqlx::PgPool;

use super::spaces::Capability;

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
            WHERE id = $1::text AND (owner = $2 OR EXISTS (
                SELECT FROM member_roles JOIN role_capabilities USING (space, role)
                WHERE member_roles.space = spaces.id AND account = $2 AND capability = $3
            ))
        "#,
        space.as_str(),
        account.uuid(),
        capability as Capability
    )
    .fetch_optional(pool)
    .await
}
