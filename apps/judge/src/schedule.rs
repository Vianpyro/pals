//! The schedule of an exercise, reread before judging it (ARD-0005, ADR-0020)

use std::collections::HashMap;

use content::{Accommodation, Schedule, ScheduleRow, Window};
use contracts::AccountId;
use sqlx::{PgConnection, types::Uuid};

// An exercise without a row gets no window: its jobs are never judged
pub async fn read_schedule(
    connection: &mut PgConnection,
    space: &str,
    exercise: &str,
    author: AccountId,
) -> sqlx::Result<Schedule> {
    let mut schedules = read_schedules(connection, space, exercise, &[author]).await?;
    Ok(schedules.remove(&author).unwrap_or_default())
}

/// The schedule of each author, in two queries whatever their number
pub(crate) async fn read_schedules(
    connection: &mut PgConnection,
    space: &str,
    exercise: &str,
    authors: &[AccountId],
) -> sqlx::Result<HashMap<AccountId, Schedule>> {
    let ids: Vec<Uuid> = authors.iter().map(|author| author.uuid()).collect();
    let mut schedules: HashMap<AccountId, Schedule> = authors
        .iter()
        .map(|author| (*author, Schedule::default()))
        .collect();

    let rows = sqlx::query!(
        r#"
            SELECT
                author AS "author!",
                scope::text AS "scope!",
                group_id,
                opens_at AS "opens_at!",
                closes_at
            FROM unnest($1::uuid[]) AS authors (author)
            CROSS JOIN LATERAL schedule_windows($2, $3, author)
        "#,
        &ids,
        space,
        exercise,
    )
    .fetch_all(&mut *connection)
    .await?;

    for row in rows {
        let window = Window {
            opens_at: row.opens_at.into(),
            closes_at: row.closes_at.map(Into::into),
        };
        let scheduled = ScheduleRow::from_columns(&row.scope, row.group_id.as_deref(), window)
            .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
        schedules
            .entry(row.author.into())
            .or_default()
            .add(scheduled);
    }

    let accommodations = sqlx::query!(
        r#"
            SELECT author AS "author!", extra_numerator, extra_denominator, extra_fixed_secs, start_shift_secs
            FROM unnest($1::uuid[]) AS authors (author)
            CROSS JOIN LATERAL accommodation_of($2, author)
        "#,
        &ids,
        space,
    )
    .fetch_all(connection)
    .await?;

    for row in accommodations {
        let accommodation = Accommodation::from_columns(
            row.extra_numerator,
            row.extra_denominator,
            row.extra_fixed_secs,
            row.start_shift_secs,
        )
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
        schedules
            .entry(row.author.into())
            .or_default()
            .accommodation = Some(accommodation);
    }

    Ok(schedules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::account;
    use content::{Accommodation, ExtraTime};
    use sqlx::PgPool;
    use std::{
        num::NonZeroU32,
        time::{Duration, SystemTime},
    };

    // alice is in g01, carol in g02; only g01 and erin's extension are open
    async fn windows(pool: &PgPool) {
        sqlx::query("INSERT INTO groups VALUES ('log200', 'g01'), ('log200', 'g02')")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO group_members VALUES ('log200', $1, 'g01'), ('log200', $2, 'g02')",
        )
        .bind(account(pool, "alice").await.uuid())
        .bind(account(pool, "carol").await.uuid())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            r#"
                INSERT INTO schedules (space, activity, group_id, account, opens_at) VALUES
                    ('log200', 'sum', NULL, NULL, now() + interval '1 hour'),
                    ('log200', 'sum', 'g01', NULL, now() - interval '1 hour'),
                    ('log200', 'sum', NULL, $1, now() - interval '1 hour')
            "#,
        )
        .bind(account(pool, "erin").await.uuid())
        .execute(pool)
        .await
        .unwrap();
    }

    // Tests connect as a superuser: read with the judge's privileges instead
    async fn read_as_judge(pool: &PgPool, exercise: &str, author: &str) -> Schedule {
        let author = account(pool, author).await;
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE judge")
            .execute(&mut *transaction)
            .await
            .unwrap();
        read_schedule(&mut transaction, "log200", exercise, author)
            .await
            .unwrap()
    }

    async fn is_open(pool: &PgPool, exercise: &str, author: &str) -> bool {
        let practice = "title = \"Sum\"\n[[slots]]\npool = [\"sum\"]\n"
            .parse()
            .unwrap();
        read_as_judge(pool, exercise, author)
            .await
            .is_open(&practice, SystemTime::now())
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judge_reads_the_author_group_window(pool: PgPool) {
        windows(&pool).await;
        assert!(is_open(&pool, "sum", "alice").await);
        assert!(!is_open(&pool, "sum", "carol").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judge_reads_the_author_extension(pool: PgPool) {
        windows(&pool).await;
        assert!(is_open(&pool, "sum", "erin").await);
        assert!(!is_open(&pool, "sum", "frank").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judge_reads_subgroup_window(pool: PgPool) {
        windows(&pool).await;
        sqlx::query("INSERT INTO groups VALUES ('log200', 'g01-a', 'g01')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE group_members SET group_id = 'g01-a' WHERE account = $1")
            .bind(account(&pool, "alice").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO schedules (space, activity, group_id, opens_at) VALUES ('log200', 'sum', 'g01-a', now() + interval '1 hour')",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(!is_open(&pool, "sum", "alice").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn exercise_without_a_row_stays_closed(pool: PgPool) {
        windows(&pool).await;
        assert!(!is_open(&pool, "other", "alice").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judge_reads_accommodation(pool: PgPool) {
        sqlx::query("INSERT INTO accommodations (space, account, extra_numerator, extra_denominator) VALUES ('log200', $1, 1, 2)")
            .bind(account(&pool, "alice").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let half = Accommodation {
            extra_time: ExtraTime::Fraction {
                numerator: 1,
                denominator: NonZeroU32::new(2).unwrap(),
            },
            start_shift: Duration::ZERO,
        };
        assert_eq!(
            read_as_judge(&pool, "sum", "alice").await.accommodation,
            Some(half)
        );
        assert_eq!(read_as_judge(&pool, "sum", "bob").await.accommodation, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn schedules_read_at_once(pool: PgPool) {
        windows(&pool).await;
        sqlx::query("INSERT INTO accommodations (space, account, extra_numerator, extra_denominator) VALUES ('log200', $1, 1, 2)")
            .bind(account(&pool, "erin").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let names = ["alice", "carol", "erin", "frank"];
        let mut authors = Vec::new();
        for name in names {
            authors.push(account(&pool, name).await);
        }
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE judge")
            .execute(&mut *transaction)
            .await
            .unwrap();
        let schedules = read_schedules(&mut transaction, "log200", "sum", &authors)
            .await
            .unwrap();

        let practice = "title = \"Sum\"\n[[slots]]\npool = [\"sum\"]\n"
            .parse()
            .unwrap();
        let open: Vec<bool> = authors
            .iter()
            .map(|author| schedules[author].is_open(&practice, SystemTime::now()))
            .collect();
        assert_eq!(open, [true, false, true, false]);
        let accommodated: Vec<bool> = authors
            .iter()
            .map(|author| schedules[author].accommodation.is_some())
            .collect();
        assert_eq!(accommodated, [false, false, true, false]);
    }
}
