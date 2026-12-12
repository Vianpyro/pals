//! The schedule of an activity, read from PostgreSQL on every access (ADR-0020)

use std::collections::HashMap;

use content::{Accommodation, Schedule, ScheduleRow, Window};
use contracts::{AccountId, Id};
use sqlx::PgPool;
use uuid::Uuid;

use super::session::Session;

// An activity without a row gets no window: closed by default
pub(super) async fn read(
    pool: &PgPool,
    session: &Session,
    space: &Id,
    activity: &Id,
) -> sqlx::Result<Schedule> {
    let mut schedules = windows(pool, space, activity, &[session.account]).await?;
    let mut schedule = schedules.remove(&session.account).unwrap_or_default();

    // Only the session's own row: the API cannot read anyone else's accommodation (ADR-0020)
    let accommodation = sqlx::query!(
        r#"
            SELECT extra_numerator, extra_denominator, extra_fixed_secs, start_shift_secs
            FROM session_accommodation(sha256($1), $2)
        "#,
        session.token.as_bytes(),
        space.as_str()
    )
    .fetch_optional(pool)
    .await?;
    schedule.accommodation = accommodation
        .map(|row| {
            Accommodation::from_columns(
                row.extra_numerator,
                row.extra_denominator,
                row.extra_fixed_secs,
                row.start_shift_secs,
            )
        })
        .transpose()
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;

    Ok(schedule)
}

/// Each student's windows, without accommodation: the API reads only the session's own (ADR-0020)
pub(super) async fn windows(
    pool: &PgPool,
    space: &Id,
    activity: &Id,
    students: &[AccountId],
) -> sqlx::Result<HashMap<AccountId, Schedule>> {
    let ids: Vec<Uuid> = students.iter().map(|student| student.uuid()).collect();
    let mut schedules: HashMap<AccountId, Schedule> = students
        .iter()
        .map(|student| (*student, Schedule::default()))
        .collect();

    let rows = sqlx::query!(
        r#"
            SELECT
                student AS "student!",
                scope::text AS "scope!",
                group_id,
                opens_at AS "opens_at!",
                closes_at
            FROM unnest($1::uuid[]) AS students (student)
            CROSS JOIN LATERAL schedule_windows($2, $3, student)
        "#,
        &ids,
        space.as_str(),
        activity.as_str()
    )
    .fetch_all(pool)
    .await?;

    for row in rows {
        let window = Window {
            opens_at: row.opens_at.into(),
            closes_at: row.closes_at.map(Into::into),
        };
        let scheduled = ScheduleRow::from_columns(&row.scope, row.group_id.as_deref(), window)
            .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
        schedules
            .entry(row.student.into())
            .or_default()
            .add(scheduled);
    }

    Ok(schedules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures,
        session::{self, Session},
    };
    use content::{ExtraTime, Sitting};
    use std::{
        assert_matches,
        time::{Duration, SystemTime},
    };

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

    // alice moves to g01-a and bob to g01-b, the labs of g01
    async fn subgroups(pool: &PgPool) {
        groups(pool).await;
        sqlx::query(
            "INSERT INTO groups VALUES ('log200', 'g01-a', 'g01'), ('log200', 'g01-b', 'g01')",
        )
        .execute(pool)
        .await
        .unwrap();
        for (student, subgroup) in [("alice", "g01-a"), ("bob", "g01-b")] {
            sqlx::query(
                "UPDATE group_members SET group_id = $2 WHERE space = 'log200' AND account = $1",
            )
            .bind(fixtures::account(pool, student).await.uuid())
            .bind(subgroup)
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
        let token = session::open(pool, account).await.unwrap();
        read(pool, &Session { account, token }, &space, &sum)
            .await
            .unwrap()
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

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn subgroup_row_wins(pool: PgPool) {
        subgroups(&pool).await;
        schedule(&pool, Some("g01"), None, false).await;
        schedule(&pool, Some("g01-a"), None, true).await;
        assert!(is_open(&pool, "alice").await);
        assert!(!is_open(&pool, "bob").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn subgroup_uses_group_row(pool: PgPool) {
        subgroups(&pool).await;
        schedule(&pool, Some("g01"), None, true).await;
        assert!(is_open(&pool, "alice").await);
        assert!(is_open(&pool, "bob").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn subgroup_row_seats_subgroup(pool: PgPool) {
        subgroups(&pool).await;
        schedule(&pool, Some("g01"), None, true).await;
        schedule(&pool, Some("g01-a"), None, true).await;
        let alice = fixtures::account(&pool, "alice").await;
        let bob = fixtures::account(&pool, "bob").await;
        let schedules = windows(
            &pool,
            &"log200".parse().unwrap(),
            &"sum".parse().unwrap(),
            &[alice, bob],
        )
        .await
        .unwrap();
        assert_matches!(schedules[&alice].sitting(alice), Some(Sitting::Group(id)) if id.as_str() == "g01-a");
        assert_matches!(schedules[&bob].sitting(bob), Some(Sitting::Group(id)) if id.as_str() == "g01");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn windows_name_their_scope(pool: PgPool) {
        subgroups(&pool).await;
        schedule(&pool, None, None, true).await;
        schedule(&pool, Some("g01"), None, true).await;
        schedule(&pool, Some("g01-a"), None, true).await;
        schedule(&pool, Some("g01-b"), None, true).await;
        schedule(&pool, None, Some("alice"), true).await;
        let scopes: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT w.scope::text, w.group_id FROM schedule_windows('log200', 'sum', $1) AS w ORDER BY w.scope",
        )
        .bind(fixtures::account(&pool, "alice").await.uuid())
        .fetch_all(&pool)
        .await
        .unwrap();
        let expected = [
            ("extension", None),
            ("subgroup", Some("g01-a")),
            ("group", Some("g01")),
            ("space", None),
        ]
        .map(|(scope, group)| (scope.to_owned(), group.map(str::to_owned)));
        assert_eq!(scopes, expected);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn subgroup_cannot_nest(pool: PgPool) {
        subgroups(&pool).await;
        let nested = sqlx::query("INSERT INTO groups VALUES ('log200', 'g01-a-1', 'g01-a')")
            .execute(&pool)
            .await;
        assert_matches!(nested, Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn reads_own_accommodation(pool: PgPool) {
        sqlx::query("INSERT INTO accommodations (space, account, extra_fixed) VALUES ('log200', $1, '30 minutes')")
            .bind(fixtures::account(&pool, "alice").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let alice = schedule_of(&pool, "alice").await.accommodation;
        let half_hour = ExtraTime::Fixed(Duration::from_mins(30));
        assert_eq!(
            alice.map(|accommodation| accommodation.extra_time),
            Some(half_hour)
        );
        assert_eq!(schedule_of(&pool, "bob").await.accommodation, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn windows_read_at_once(pool: PgPool) {
        groups(&pool).await;
        schedule(&pool, Some("g01"), None, true).await;
        schedule(&pool, None, Some("erin"), true).await;
        let erin = fixtures::account(&pool, "erin").await;
        sqlx::query("INSERT INTO accommodations (space, account, extra_fixed) VALUES ('log200', $1, '30 minutes')")
            .bind(erin.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let (alice, carol) = (
            fixtures::account(&pool, "alice").await,
            fixtures::account(&pool, "carol").await,
        );
        let (space, sum) = ("log200".parse().unwrap(), "sum".parse().unwrap());

        let schedules = windows(&pool, &space, &sum, &[alice, carol, erin])
            .await
            .unwrap();

        assert_matches!(schedules[&alice].sitting(alice), Some(Sitting::Group(id)) if id.as_str() == "g01");
        assert_matches!(schedules[&carol].sitting(carol), None);
        assert_matches!(schedules[&erin].sitting(erin), Some(Sitting::Student(student)) if student == erin);
        assert_eq!(schedules[&erin].accommodation, None);
    }
}
