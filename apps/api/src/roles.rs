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
            WHERE id = $1::text AND holds (id, $2, $3)
        "#,
        space.as_str(),
        account.uuid(),
        capability as Capability
    )
    .fetch_optional(pool)
    .await
}
