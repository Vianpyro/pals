//! The graded sittings still open, which a deployment must not slow (ADR-0044, ADR-0048)

use std::{collections::HashMap, fmt, io, path::Path, time::SystemTime};

use content::{Release, Revision, Schedule, Sitting};
use contracts::{AccountId, Id};
use sqlx::{PgConnection, types::Uuid};

use crate::schedule::read_schedules;

/// A sitting of the activity, and the release it opened on
pub struct Pin {
    group: Option<String>,
    account: Option<Uuid>,
    release: Revision,
}

impl Pin {
    fn is(&self, sitting: Sitting) -> bool {
        let (group, account) = sitting.owner();
        self.group.as_deref() == group.map(Id::as_str)
            && self.account == account.map(AccountId::uuid)
    }
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.group, self.account) {
            (Some(group), _) => write!(f, "group {group}"),
            (None, Some(account)) => write!(f, "student {account}"),
            (None, None) => f.write_str("space"),
        }
    }
}

/// The sittings of one activity, and the schedule of each member of its space
pub struct Sittings {
    pub space: String,
    pub activity: String,
    course: String,
    pins: Vec<Pin>,
    members: HashMap<AccountId, Schedule>,
}

impl Sittings {
    /// Each sitting a member may still work in, read on the release it opened on
    pub fn open(&self, courses: &Path, now: SystemTime) -> io::Result<Vec<&Pin>> {
        let id: Id = self
            .activity
            .parse()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let course = courses.join(&self.course);
        let mut open = Vec::new();
        for pin in &self.pins {
            let activity = content::activity(&Release::at(&course, pin.release.clone()), &id)?;
            let working = self.members.iter().any(|(member, schedule)| {
                schedule
                    .sitting(*member)
                    .is_some_and(|sitting| pin.is(sitting))
                    && !schedule.has_closed(&activity, now)
            });
            if working {
                open.push(pin);
            }
        }
        Ok(open)
    }
}

pub async fn read_sittings(connection: &mut PgConnection) -> sqlx::Result<Vec<Sittings>> {
    let candidates = sqlx::query!(
        r#"
            SELECT space AS "space!", course AS "course!", activity AS "activity!", members AS "members!"
            FROM sitting_candidates()
        "#
    )
    .fetch_all(&mut *connection)
    .await?;

    let mut all = Vec::new();
    for candidate in candidates {
        let members: Vec<AccountId> = candidate.members.into_iter().map(Into::into).collect();
        let pins = pins(connection, &candidate.space, &candidate.activity).await?;
        let members =
            read_schedules(connection, &candidate.space, &candidate.activity, &members).await?;
        all.push(Sittings {
            space: candidate.space,
            activity: candidate.activity,
            course: candidate.course,
            pins,
            members,
        });
    }
    Ok(all)
}

pub(crate) async fn pins(
    connection: &mut PgConnection,
    space: &str,
    activity: &str,
) -> sqlx::Result<Vec<Pin>> {
    let rows = sqlx::query!(
        r#"
            SELECT group_id::text AS "group", account, release AS "release!"
            FROM sittings
            WHERE space = $1::text AND activity = $2::text
        "#,
        space,
        activity
    )
    .fetch_all(connection)
    .await?;
    rows.into_iter()
        .map(|row| {
            let release = row
                .release
                .parse()
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            Ok(Pin {
                group: row.group,
                account: row.account,
                release,
            })
        })
        .collect()
}

pub(crate) fn pinned<'p>(pins: &'p [Pin], sitting: Sitting) -> Option<&'p Revision> {
    pins.iter()
        .find(|pin| pin.is(sitting))
        .map(|pin| &pin.release)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{account, courses};
    use sqlx::PgPool;

    async fn enroll(pool: &PgPool, student: &str) -> AccountId {
        let account = account(pool, student).await;
        sqlx::query("INSERT INTO member_roles VALUES ('log200', $1, 'student')")
            .bind(account.uuid())
            .execute(pool)
            .await
            .unwrap();
        account
    }

    async fn schedule(
        pool: &PgPool,
        activity: &str,
        group: Option<&str>,
        opened: &str,
        closes: &str,
    ) {
        sqlx::query(
            "INSERT INTO schedules (space, activity, group_id, opens_at, closes_at) VALUES ('log200', $1, $2, now() - $3::interval, now() + $4::interval)",
        )
        .bind(activity)
        .bind(group)
        .bind(opened)
        .bind(closes)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn pin(pool: &PgPool, activity: &str, group: Option<&str>, release: &str) {
        sqlx::query(
            "INSERT INTO sittings (space, activity, group_id, release) VALUES ('log200', $1, $2, $3)",
        )
        .bind(activity)
        .bind(group)
        .bind(release)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn read_as_judge(pool: &PgPool) -> Vec<Sittings> {
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE judge")
            .execute(&mut *transaction)
            .await
            .unwrap();
        let sittings = read_sittings(&mut transaction).await.unwrap();
        transaction.rollback().await.unwrap();
        sittings
    }

    async fn open(pool: &PgPool) -> Vec<String> {
        let now = SystemTime::now();
        let mut lines = Vec::new();
        for sittings in read_as_judge(pool).await {
            for pin in sittings.open(courses(), now).unwrap() {
                lines.push(format!("{} {} {pin}", sittings.space, sittings.activity));
            }
        }
        lines
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn open_sitting_is_listed(pool: PgPool) {
        enroll(&pool, "etudiant1").await;
        schedule(&pool, "sum", None, "1 hour", "1 hour").await;
        pin(&pool, "sum", None, "abc123").await;
        assert_eq!(open(&pool).await, ["log200 sum space"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn closed_sitting_is_left_out(pool: PgPool) {
        enroll(&pool, "etudiant1").await;
        schedule(&pool, "sum", None, "1 hour", "-1 minute").await;
        pin(&pool, "sum", None, "abc123").await;
        assert!(open(&pool).await.is_empty());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unpinned_activity_is_left_out(pool: PgPool) {
        enroll(&pool, "etudiant1").await;
        schedule(&pool, "sum", None, "1 hour", "1 hour").await;
        assert!(open(&pool).await.is_empty());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn timed_sitting_closes(pool: PgPool) {
        enroll(&pool, "etudiant1").await;
        schedule(&pool, "quiz", None, "70 minutes", "1 day").await;
        pin(&pool, "quiz", None, "abc123").await;
        assert!(open(&pool).await.is_empty());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn extra_time_keeps_sitting(pool: PgPool) {
        enroll(&pool, "etudiant1").await;
        let accommodated = enroll(&pool, "etudiant2").await;
        sqlx::query("INSERT INTO accommodations (space, account, extra_numerator, extra_denominator) VALUES ('log200', $1, 1, 2)")
            .bind(accommodated.uuid())
            .execute(&pool)
            .await
            .unwrap();
        schedule(&pool, "quiz", None, "70 minutes", "1 day").await;
        pin(&pool, "quiz", None, "abc123").await;
        assert_eq!(open(&pool).await, ["log200 quiz space"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn group_sitting_names_group(pool: PgPool) {
        let student = enroll(&pool, "etudiant1").await;
        sqlx::query("INSERT INTO groups VALUES ('log200', 'g01'), ('log200', 'g02')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO group_members VALUES ('log200', $1, 'g01')")
            .bind(student.uuid())
            .execute(&pool)
            .await
            .unwrap();
        schedule(&pool, "sum", Some("g01"), "1 hour", "1 hour").await;
        schedule(&pool, "sum", Some("g02"), "1 hour", "1 hour").await;
        pin(&pool, "sum", Some("g01"), "abc123").await;
        pin(&pool, "sum", Some("g02"), "abc123").await;
        assert_eq!(open(&pool).await, ["log200 sum group g01"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn missing_release_fails(pool: PgPool) {
        enroll(&pool, "etudiant1").await;
        schedule(&pool, "sum", None, "1 hour", "1 hour").await;
        pin(&pool, "sum", None, "fff999").await;
        let sittings = read_as_judge(&pool).await;
        assert!(sittings[0].open(courses(), SystemTime::now()).is_err());
    }
}
