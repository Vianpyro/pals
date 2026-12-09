//! The release a graded sitting opened on (ADR-0044)

use content::{Revision, Seat, Sitting};
use contracts::{AccountId, Id};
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

/// The release each sitting of an activity opened on
pub(super) struct Pins(Vec<Pin>);

struct Pin {
    group: Option<Id>,
    account: Option<AccountId>,
    release: Revision,
}

impl Pins {
    pub(super) fn release(&self, sitting: Sitting) -> Option<&Revision> {
        self.0
            .iter()
            .find(|pin| (pin.group.as_ref(), pin.account) == sitting.owner())
            .map(|pin| &pin.release)
    }
}

pub(super) async fn pins(pool: &PgPool, space: &Id, activity: &Id) -> sqlx::Result<Pins> {
    let rows = sqlx::query!(
        r#"
            SELECT group_id::text AS "group", account, release AS "release!"
            FROM sittings
            WHERE space = $1::text AND activity = $2::text
        "#,
        space.as_str(),
        activity.as_str()
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(Pin {
                group: row
                    .group
                    .map(|group| group.parse())
                    .transpose()
                    .map_err(|error| sqlx::Error::Decode(Box::new(error)))?,
                account: row.account.map(AccountId::from),
                release: row
                    .release
                    .parse()
                    .map_err(|error| sqlx::Error::Decode(Box::new(error)))?,
            })
        })
        .collect::<sqlx::Result<_>>()
        .map(Pins)
}
