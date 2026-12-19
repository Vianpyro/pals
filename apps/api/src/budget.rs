//! How many LDAP sign-ins may fail before the API stops asking the directory (ADR-0057)

use std::{net::IpAddr, num::NonZeroU32, time::Duration};

use contracts::LdapSubject;
use sqlx::PgPool;
use uuid::Uuid;

use super::directory::SignInError;

// Stops one attacker at one address, well before the identifier's budget blocks everyone
const PER_ADDRESS: i64 = 3;

/// What the host allows per identifier, below the failures that make the directory lock the account
#[derive(Debug, Clone, Copy)]
pub(super) struct Budget {
    per_identifier: NonZeroU32,
    window_minutes: NonZeroU32,
}

#[derive(Debug)]
pub(super) enum Reservation {
    Granted(Attempt),
    Exhausted { retry_after: Duration },
}

/// A sign-in that counts as a failure until it is settled otherwise
#[derive(Debug)]
#[must_use = "an attempt left unsettled counts as a failure"]
pub(super) struct Attempt {
    id: Uuid,
    identifier: String,
}

impl Budget {
    pub(super) fn new(per_identifier: NonZeroU32, window_minutes: NonZeroU32) -> Self {
        Self {
            per_identifier,
            window_minutes,
        }
    }

    fn minutes(self) -> i32 {
        i32::try_from(self.window_minutes.get()).unwrap_or(i32::MAX)
    }

    /// Takes one attempt from both budgets, or tells when one has room again
    pub(super) async fn reserve(
        self,
        pool: &PgPool,
        subject: &LdapSubject,
        address: IpAddr,
    ) -> sqlx::Result<Reservation> {
        let identifier = subject.as_str();
        let address = address.to_string();
        let mut transaction = pool.begin().await?;
        // Concurrent attempts on one identifier count one after the other, never past the budget
        sqlx::query!(
            "SELECT FROM pg_advisory_xact_lock(hashtext($1))",
            identifier
        )
        .execute(&mut *transaction)
        .await?;

        let spent = sqlx::query!(
            r#"
                SELECT
                    count(*) AS "identifier!",
                    count(*) FILTER (WHERE address = $2::text::inet) AS "address!",
                    ceil(extract(epoch FROM min(at) + make_interval(mins => $3) - now()))::int8 AS identifier_free,
                    ceil(extract(epoch FROM min(at) FILTER (WHERE address = $2::text::inet) + make_interval(mins => $3) - now()))::int8 AS address_free
                FROM sign_in_failures
                WHERE identifier = $1 AND at > now() - make_interval(mins => $3)
            "#,
            identifier,
            address,
            self.minutes()
        )
        .fetch_one(&mut *transaction)
        .await?;

        let exhausted = [
            (spent.identifier >= i64::from(self.per_identifier.get()))
                .then_some(spent.identifier_free),
            (spent.address >= PER_ADDRESS).then_some(spent.address_free),
        ];
        if let Some(free) = exhausted.into_iter().flatten().max() {
            let seconds = free.unwrap_or(0).max(1);
            return Ok(Reservation::Exhausted {
                retry_after: Duration::from_secs(seconds.unsigned_abs()),
            });
        }

        let id = sqlx::query_scalar!(
            "INSERT INTO sign_in_failures (id, identifier, address) VALUES (uuidv7(), $1, $2::text::inet) RETURNING id",
            identifier,
            address
        )
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Reservation::Granted(Attempt {
            id,
            identifier: identifier.to_owned(),
        }))
    }

    /// Forgets the failures no budget counts any more
    pub(super) async fn purge(self, pool: &PgPool) -> sqlx::Result<u64> {
        let purged = sqlx::query!(
            "DELETE FROM sign_in_failures WHERE at <= now() - make_interval(mins => $1)",
            self.minutes()
        )
        .execute(pool)
        .await?;
        Ok(purged.rows_affected())
    }
}

impl Attempt {
    /// A refusal stays counted; a sign-in clears the identifier, as the directory does
    pub(super) async fn settle<T>(
        self,
        pool: &PgPool,
        outcome: &Result<T, SignInError>,
    ) -> sqlx::Result<()> {
        match outcome {
            Err(SignInError::Refused) => {}
            Err(SignInError::Unavailable) => {
                sqlx::query!("DELETE FROM sign_in_failures WHERE id = $1", self.id)
                    .execute(pool)
                    .await?;
            }
            Ok(_) => {
                sqlx::query!(
                    "DELETE FROM sign_in_failures WHERE identifier = $1",
                    self.identifier
                )
                .execute(pool)
                .await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn budget(per_identifier: u32) -> Budget {
        Budget::new(
            NonZeroU32::new(per_identifier).unwrap(),
            NonZeroU32::new(30).unwrap(),
        )
    }

    fn subject() -> LdapSubject {
        "etudiant1".parse().unwrap()
    }

    fn address(last: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, last])
    }

    async fn attempt(pool: &PgPool, budget: Budget, last: u8) -> Reservation {
        budget
            .reserve(pool, &subject(), address(last))
            .await
            .unwrap()
    }

    async fn refused(pool: &PgPool, budget: Budget, last: u8) {
        let Reservation::Granted(attempt) = attempt(pool, budget, last).await else {
            panic!("the budget is spent too early");
        };
        let outcome: Result<(), _> = Err(SignInError::Refused);
        attempt.settle(pool, &outcome).await.unwrap();
    }

    async fn failures(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM sign_in_failures")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn address_budget_blocks_address(pool: PgPool) {
        for _ in 0..3 {
            refused(&pool, budget(10), 1).await;
        }
        let blocked = attempt(&pool, budget(10), 1).await;
        let Reservation::Exhausted { retry_after } = blocked else {
            panic!("{blocked:?}");
        };
        assert!(
            retry_after > Duration::from_secs(29 * 60),
            "{retry_after:?}"
        );
        assert!(
            retry_after <= Duration::from_secs(30 * 60),
            "{retry_after:?}"
        );
        assert!(matches!(
            attempt(&pool, budget(10), 2).await,
            Reservation::Granted(_)
        ));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn identifier_budget_blocks_everywhere(pool: PgPool) {
        for last in [1, 1, 2, 2] {
            refused(&pool, budget(4), last).await;
        }
        assert!(matches!(
            attempt(&pool, budget(4), 3).await,
            Reservation::Exhausted { .. }
        ));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn sign_in_clears_failures(pool: PgPool) {
        refused(&pool, budget(4), 1).await;
        refused(&pool, budget(4), 2).await;
        let Reservation::Granted(attempt) = attempt(&pool, budget(4), 3).await else {
            panic!("the budget is spent too early");
        };
        attempt.settle(&pool, &Ok(())).await.unwrap();
        assert_eq!(failures(&pool).await, 0);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn unavailable_is_not_counted(pool: PgPool) {
        refused(&pool, budget(4), 1).await;
        let Reservation::Granted(attempt) = attempt(&pool, budget(4), 1).await else {
            panic!("the budget is spent too early");
        };
        let outcome: Result<(), _> = Err(SignInError::Unavailable);
        attempt.settle(&pool, &outcome).await.unwrap();
        assert_eq!(failures(&pool).await, 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn concurrent_attempts_stay_in_budget(pool: PgPool) {
        let api = fixtures::as_api(&pool).await;
        let subject = subject();
        let reservations = futures_util::future::join_all(
            (1..=10).map(|last| budget(4).reserve(&api, &subject, address(last))),
        )
        .await;
        let granted = reservations
            .into_iter()
            .filter(|reservation| matches!(reservation, Ok(Reservation::Granted(_))))
            .count();
        assert_eq!(granted, 4);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn purge_keeps_counted_failures(pool: PgPool) {
        sqlx::query(
            "INSERT INTO sign_in_failures (id, identifier, address, at) VALUES (uuidv7(), 'etudiant1', '192.0.2.1', now() - interval '31 minutes')",
        )
        .execute(&pool)
        .await
        .unwrap();
        refused(&pool, budget(4), 1).await;
        let api = fixtures::as_api(&pool).await;
        assert_eq!(budget(4).purge(&api).await.unwrap(), 1);
        assert_eq!(failures(&pool).await, 1);
    }
}
