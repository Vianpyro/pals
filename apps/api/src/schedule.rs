//! The schedule of an activity, read from PostgreSQL on every access (ADR-0020)

use content::{GroupWindow, Schedule, Window};
use contracts::{AccountId, Id};
use sqlx::PgPool;

// An activity without a row gets no window: closed by default
pub(super) async fn read(
    pool: &PgPool,
    space: &Id,
    activity: &Id,
    account: AccountId,
) -> sqlx::Result<Schedule> {
    let rows = sqlx::query!(
        r#"
            SELECT
                extension AS "extension!",
                group_id,
                opens_at AS "opens_at!",
                closes_at
            FROM schedule_windows($1, $2, $3)
        "#,
        space.as_str(),
        activity.as_str(),
        account.uuid()
    )
    .fetch_all(pool)
    .await?;

    let mut schedule = Schedule::default();
    for row in rows {
        let window = Window {
            opens_at: row.opens_at.into(),
            closes_at: row.closes_at.map(Into::into),
        };
        match (row.extension, row.group_id) {
            (true, _) => schedule.extension = Some(window),
            (false, Some(id)) => {
                let id = id
                    .parse()
                    .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
                schedule.group = Some(GroupWindow { id, window })
            }
            (false, None) => schedule.space = Some(window),
        }
    }

    Ok(schedule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use content::Sitting;
    use std::{assert_matches, time::SystemTime};

    // In log200, alice and bob are in g01 and carol in g02; dave is in g01 of log121 only
    async fn groups(pool: &PgPool) {
        sqlx::query(
            "INSERT INTO groups VALUES ('log200', 'g01'), ('log200', 'g02'), ('log121', 'g01')",
        )
        .execute(pool)
        .await
        .unwrap();
        for (space, student, group) in [
            ("log200", "alice", "g01"),
            ("log200", "bob", "g01"),
            ("log200", "carol", "g02"),
            ("log121", "dave", "g01"),
        ] {
            sqlx::query("INSERT INTO group_members VALUES ($1, $2, $3)")
                .bind(space)
                .bind(fixtures::account(pool, student).await.uuid())
                .bind(group)
                .execute(pool)
                .await
                .unwrap();
        }
    }

    // Opened an hour ago, or opens in an hour
    async fn schedule(pool: &PgPool, group: Option<&str>, student: Option<&str>, open: bool) {
        let opens_in = if open { "-1 hour" } else { "1 hour" };
        let account = match student {
            Some(student) => Some(fixtures::account(pool, student).await.uuid()),
            None => None,
        };
        sqlx::query(
            r#"
                INSERT INTO schedules (space, activity, group_id, account, opens_at)
                VALUES ('log200', 'sum', $1, $2, now() + $3::interval)
            "#,
        )
        .bind(group)
        .bind(account)
        .bind(opens_in)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn schedule_of(pool: &PgPool, student: &str) -> Schedule {
        let space = "log200".parse().unwrap();
        let sum = "sum".parse().unwrap();
        let account = fixtures::account(pool, student).await;
        read(pool, &space, &sum, account).await.unwrap()
    }

    async fn is_open(pool: &PgPool, student: &str) -> bool {
        let practice = "title = \"Somme\"\n[[slots]]\npool = [\"sum\"]\n"
            .parse()
            .unwrap();
        schedule_of(pool, student)
            .await
            .is_open(&practice, SystemTime::now())
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn extension_keeps_sitting(pool: PgPool) {
        groups(&pool).await;
        schedule(&pool, None, None, true).await;
        schedule(&pool, Some("g01"), None, true).await;
        schedule(&pool, None, Some("bob"), true).await;
        let bob = schedule_of(&pool, "bob").await;
        let carol = schedule_of(&pool, "carol").await;
        let account = fixtures::account(&pool, "bob").await;
        assert_matches!(bob.sitting(account), Some(Sitting::Group(id)) if id.as_str() == "g01");
        let account = fixtures::account(&pool, "carol").await;
        assert_matches!(carol.sitting(account), Some(Sitting::Space));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn open_for_one_group_not_another(pool: PgPool) {
        groups(&pool).await;
        schedule(&pool, Some("g01"), None, true).await;
        schedule(&pool, Some("g02"), None, false).await;
        assert!(is_open(&pool, "alice").await);
        assert!(!is_open(&pool, "carol").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn group_row_wins_over_space_row(pool: PgPool) {
        groups(&pool).await;
        schedule(&pool, None, None, true).await;
        schedule(&pool, Some("g01"), None, false).await;
        assert!(!is_open(&pool, "alice").await);
        assert!(is_open(&pool, "carol").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn extension_wins_over_group_row(pool: PgPool) {
        groups(&pool).await;
        schedule(&pool, Some("g01"), None, false).await;
        schedule(&pool, None, Some("alice"), true).await;
        assert!(is_open(&pool, "alice").await);
        assert!(!is_open(&pool, "bob").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn space_row_applies_without_a_group(pool: PgPool) {
        schedule(&pool, None, None, true).await;
        assert!(is_open(&pool, "erin").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn other_spaces_group_is_ignored(pool: PgPool) {
        groups(&pool).await;
        schedule(&pool, Some("g01"), None, true).await;
        assert!(!is_open(&pool, "dave").await);
    }
}
