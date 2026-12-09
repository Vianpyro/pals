//! The release a graded sitting opened on (ADR-0044)

use content::{Revision, Seat};
use sqlx::PgPool;

pub(super) async fn pinned(pool: &PgPool, seat: Seat<'_>) -> sqlx::Result<Option<Revision>> {
    let (group, account) = seat.sitting.owner();
    let release = sqlx::query_scalar!(
        r#"
            SELECT release AS "release!" FROM sittings
            WHERE space = $1::text AND activity = $2::text
                AND group_id IS NOT DISTINCT FROM $3::text AND account IS NOT DISTINCT FROM $4
        "#,
        seat.space.as_str(),
        seat.activity.as_str(),
        group.map(|group| group.as_str()),
        account.map(|account| account.uuid())
    )
    .fetch_optional(pool)
    .await?;
    release
        .map(|release| release.parse())
        .transpose()
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

/// The sitting's release: `active` if this opening is its first
pub(super) async fn pin(
    pool: &PgPool,
    seat: Seat<'_>,
    active: &Revision,
) -> sqlx::Result<Revision> {
    let (group, account) = seat.sitting.owner();
    sqlx::query!(
        r#"
            INSERT INTO sittings (space, activity, group_id, account, release)
            VALUES ($1::text, $2::text, $3::text, $4, $5::text)
            ON CONFLICT ON CONSTRAINT sittings_key DO NOTHING
        "#,
        seat.space.as_str(),
        seat.activity.as_str(),
        group.map(|group| group.as_str()),
        account.map(|account| account.uuid()),
        active.as_str(),
    )
    .execute(pool)
    .await?;
    pinned(pool, seat).await?.ok_or(sqlx::Error::RowNotFound)
}
