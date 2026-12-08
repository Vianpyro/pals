//! The schedule of an exercise, reread before judging it (ARD-0005, ADR-0020)

use content::{GroupWindow, Schedule, Window};
use contracts::AccountId;
use sqlx::PgConnection;

// An exercise without a row gets no window: its jobs are never judged
pub async fn read_schedule(
    connection: &mut PgConnection,
    space: &str,
    exercise: &str,
    author: AccountId,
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
        space,
        exercise,
        author.uuid()
    )
    .fetch_all(connection)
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
                schedule.group = Some(GroupWindow { id, window });
            }
            (false, None) => schedule.space = Some(window),
        }
    }

    Ok(schedule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::account;
    use sqlx::PgPool;
    use std::time::SystemTime;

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
    async fn is_open(pool: &PgPool, exercise: &str, author: &str) -> bool {
        let practice = "title = \"Sum\"\n[[slots]]\npool = [\"sum\"]\n"
            .parse()
            .unwrap();
        let author = account(pool, author).await;
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE judge")
            .execute(&mut *transaction)
            .await
            .unwrap();
        read_schedule(&mut transaction, "log200", exercise, author)
            .await
            .unwrap()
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
    async fn exercise_without_a_row_stays_closed(pool: PgPool) {
        windows(&pool).await;
        assert!(!is_open(&pool, "other", "alice").await);
    }
}
