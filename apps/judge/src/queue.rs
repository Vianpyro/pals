//! Jobs claimed from the PostgreSQL queue (ADR-0001)

use std::{
    collections::{HashMap, hash_map::Entry},
    io,
    path::Path,
    pin::pin,
    time::{Duration, SystemTime},
};

use content::{Activity, Release, Revision};
use contracts::{AccountId, Id};
use sqlx::{
    PgConnection,
    types::{Uuid, time::OffsetDateTime},
};
use tokio::time::{self, Instant};

use crate::{
    BuildReport, CaseReport, JobKind, TestReport, Verdict,
    schedule::read_schedules,
    sittings::{pinned, pins},
};

#[derive(Debug)]
pub struct Job {
    pub id: Uuid,
    pub contract: i32,
    pub kind: JobKind,
    pub space: String,
    pub course: String,
    pub activity: String,
    pub exercise: String,
    pub release: String,
    pub author: AccountId,
    /// A `contracts::Work`, parsed by the judge because it does not trust the queue (ADR-0041)
    pub work: String,
    pub enqueued_at: OffsetDateTime,
}

pub async fn claim(connection: &mut PgConnection) -> sqlx::Result<Option<Job>> {
    // RETURNS TABLE hides nullability from the macros, but every column is NOT NULL in jobs
    sqlx::query_as!(
        Job,
        r#"
            SELECT
                id AS "id!",
                contract AS "contract!",
                kind AS "kind!: JobKind",
                space AS "space!: String",
                course AS "course!: String",
                activity AS "activity!: String",
                exercise AS "exercise!: String",
                release AS "release!: String",
                author AS "author!",
                work::text AS "work!",
                enqueued_at AS "enqueued_at!"
            FROM claim_job()
        "#
    )
    .fetch_optional(connection)
    .await
}

/// Whether the judge still held the job when the database took its write
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    Held,
    Lost,
}

impl From<bool> for Claim {
    fn from(held: bool) -> Self {
        if held { Self::Held } else { Self::Lost }
    }
}

async fn renew(connection: &mut PgConnection, job: Uuid) -> sqlx::Result<Claim> {
    sqlx::query_scalar!(r#"SELECT renew_job($1) AS "renewed!""#, job)
        .fetch_one(connection)
        .await
        .map(Claim::from)
}

/// Runs `work` while renewing the job's lease every `period`, so no other judge reclaims it
pub async fn leased<T>(
    connection: &mut PgConnection,
    job: Uuid,
    period: Duration,
    work: impl Future<Output = T>,
) -> sqlx::Result<T> {
    let mut work = pin!(work);
    let mut renewals = time::interval_at(Instant::now() + period, period);
    loop {
        tokio::select! {
            output = &mut work => return Ok(output),
                _ = renewals.tick() => renew(connection, job).await?,
        };
    }
}

pub async fn finish(
    connection: &mut PgConnection,
    job: Uuid,
    verdicts: &[Verdict],
) -> sqlx::Result<Claim> {
    sqlx::query_scalar!(
        r#"SELECT finish_job($1, $2) AS "finished!""#,
        job,
        verdicts as &[Verdict]
    )
    .fetch_one(connection)
    .await
    .map(Claim::from)
}

pub async fn finish_choice(
    connection: &mut PgConnection,
    job: Uuid,
    score: u8,
) -> sqlx::Result<Claim> {
    sqlx::query_scalar!(
        r#"SELECT finish_choice($1, $2) AS "finished!""#,
        job,
        i16::from(score),
    )
    .fetch_one(connection)
    .await
    .map(Claim::from)
}

#[derive(sqlx::Type, Clone, Copy)]
#[sqlx(type_name = "build_outcome", rename_all = "kebab-case")]
enum BuildOutcome {
    Built,
    Failed,
    TimedOut,
}

pub async fn report_build(
    connection: &mut PgConnection,
    job: Uuid,
    report: &BuildReport,
) -> sqlx::Result<Claim> {
    let (outcome, diagnostics, truncated) = match report {
        BuildReport::Built {
            diagnostics,
            truncated,
        } => (BuildOutcome::Built, Some(diagnostics), Some(*truncated)),
        BuildReport::Failed {
            diagnostics,
            truncated,
        } => (BuildOutcome::Failed, Some(diagnostics), Some(*truncated)),
        BuildReport::TimedOut => (BuildOutcome::TimedOut, None, None),
    };
    sqlx::query_scalar!(
        r#"SELECT report_build($1, $2, $3, $4) AS "reported!""#,
        job,
        outcome as BuildOutcome,
        diagnostics,
        truncated
    )
    .fetch_one(connection)
    .await
    .map(Claim::from)
}

pub async fn report_case(
    connection: &mut PgConnection,
    job: Uuid,
    report: &CaseReport,
) -> sqlx::Result<Claim> {
    sqlx::query_scalar!(
        r#"SELECT report_case($1, $2, $3, $4, $5) AS "reported!""#,
        job,
        report.position,
        report.verdict as Verdict,
        report.actual,
        report.truncated
    )
    .fetch_one(connection)
    .await
    .map(Claim::from)
}

pub async fn report_test(
    connection: &mut PgConnection,
    job: Uuid,
    position: i32,
    report: &TestReport,
) -> sqlx::Result<Claim> {
    sqlx::query_scalar!(
        r#"SELECT report_test($1, $2, $3, $4, $5) AS "reported!""#,
        job,
        position,
        report.name.as_str(),
        report.result.verdict() as Verdict,
        report.result.message()
    )
    .fetch_one(connection)
    .await
    .map(Claim::from)
}

pub async fn finish_tests(
    connection: &mut PgConnection,
    job: Uuid,
    reports: &[TestReport],
) -> sqlx::Result<Claim> {
    let names: Vec<&str> = reports.iter().map(|report| report.name.as_str()).collect();
    let verdicts: Vec<Verdict> = reports
        .iter()
        .map(|report| report.result.verdict())
        .collect();
    let messages: Vec<Option<&str>> = reports
        .iter()
        .map(|report| report.result.message())
        .collect();
    sqlx::query_scalar!(
        r#"SELECT finish_tests($1, $2, $3, $4) AS "finished!""#,
        job,
        &names as &[&str],
        &verdicts as &[Verdict],
        &messages as &[Option<&str>]
    )
    .fetch_one(connection)
    .await
    .map(Claim::from)
}

pub async fn fail(connection: &mut PgConnection, job: Uuid) -> sqlx::Result<Claim> {
    sqlx::query_scalar!(r#"SELECT fail_job($1) AS "failed!""#, job)
        .fetch_one(connection)
        .await
        .map(Claim::from)
}

pub async fn enqueue_finals(connection: &mut PgConnection, courses: &Path) -> sqlx::Result<i32> {
    let candidates = sqlx::query!(
        r#"
            SELECT space AS "space!", course AS "course!", activity AS "activity!", authors AS "authors!"
            FROM final_candidates()
        "#
    ).fetch_all(&mut *connection).await?;

    let now = SystemTime::now();
    let mut queued = 0;
    for candidate in candidates {
        let authors: Vec<AccountId> = candidate.authors.into_iter().map(Into::into).collect();
        let finals = Finals {
            course: &courses.join(&candidate.course),
            space: &candidate.space,
            activity: &candidate.activity,
            now,
        };
        queued += finals.enqueue(connection, &authors).await?;
    }

    Ok(queued)
}

/// The final submissions of one activity whose drafts are waiting
struct Finals<'a> {
    course: &'a Path,
    space: &'a str,
    activity: &'a str,
    now: SystemTime,
}

impl Finals<'_> {
    async fn enqueue(
        &self,
        connection: &mut PgConnection,
        authors: &[AccountId],
    ) -> sqlx::Result<i32> {
        let (id, active) = match self.scope() {
            Ok(scope) => scope,
            Err(error) => return Ok(self.skip(&error)),
        };

        let schedules = read_schedules(connection, self.space, self.activity, authors).await?;
        let pins = pins(connection, self.space, self.activity).await?;
        let mut activities = HashMap::new();
        let mut queued = 0;

        for author in authors {
            let schedule = &schedules[author];
            let release = schedule
                .sitting(*author)
                .and_then(|sitting| pinned(&pins, sitting))
                .unwrap_or_else(|| active.revision());
            let activity = match self.read(&mut activities, &id, release) {
                Ok(activity) => activity,
                Err(error) => {
                    self.skip(&error);
                    continue;
                }
            };
            if activity.has_final_submission() && schedule.has_closed(activity, self.now) {
                queued += sqlx::query_scalar!(
                    r#"SELECT enqueue_final($1, $2, $3, $4) as "queued!""#,
                    self.space,
                    self.activity,
                    release.as_str(),
                    author.uuid()
                )
                .fetch_one(&mut *connection)
                .await?;
            }
        }

        Ok(queued)
    }

    fn scope(&self) -> io::Result<(Id, Release)> {
        let id = self
            .activity
            .parse()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok((id, Release::active(self.course)?))
    }

    fn read<'c>(
        &self,
        activities: &'c mut HashMap<Revision, Activity>,
        id: &Id,
        release: &Revision,
    ) -> io::Result<&'c Activity> {
        match activities.entry(release.clone()) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let activity = content::activity(&Release::at(self.course, release.clone()), id)?;
                Ok(entry.insert(activity))
            }
        }
    }

    fn skip(&self, error: &io::Error) -> i32 {
        if error.kind() != io::ErrorKind::NotFound {
            eprintln!("judge: finals of {}: {error}", self.activity);
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        TestResult,
        fixtures::{account, courses},
    };
    use serde_json::{Value, json};
    use sqlx::{PgPool, Postgres, Transaction};

    const AS_JUDGE: &str = "SET LOCAL ROLE judge";
    const AS_API: &str = "SET LOCAL ROLE api";

    async fn enqueue(pool: &PgPool) -> Uuid {
        sqlx::query_scalar(
            r#"
                INSERT INTO jobs (contract, release, space, activity, exercise, work, author)
                VALUES (1, 'abc123', 'log200', 'sum', 'sum', '{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(0)"}]}', $1)
                RETURNING id
            "#,
        )
        .bind(account(pool, "etudiant1").await.uuid())
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn enqueue_kind(pool: &PgPool, kind: JobKind) {
        sqlx::query(
            r#"
                INSERT INTO jobs (contract, release, kind, space, activity, exercise, work, author)
                VALUES (1, 'abc123', $1, 'log200', 'sum', 'sum', '{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(0)"}]}', $2)
            "#,
        )
        .bind(kind)
        .bind(account(pool, "etudiant1").await.uuid())
        .execute(pool)
        .await
        .unwrap();
    }

    // Tests connect as a superuser, so each check switches to the role it tests
    async fn begin_as(pool: &PgPool, role: &'static str) -> Transaction<'static, Postgres> {
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query(role).execute(&mut *transaction).await.unwrap();
        transaction
    }

    async fn claim_as_judge(pool: &PgPool) -> Option<Uuid> {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let job = claim(&mut transaction).await.unwrap();
        transaction.commit().await.unwrap();
        job.map(|job| job.id)
    }

    async fn claimed_kind(pool: &PgPool) -> JobKind {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let job = claim(&mut transaction).await.unwrap().unwrap();
        transaction.commit().await.unwrap();
        job.kind
    }

    async fn finish_as_judge(pool: &PgPool, job: Uuid, verdicts: &[Verdict]) -> Claim {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let finished = finish(&mut transaction, job, verdicts).await.unwrap();
        transaction.commit().await.unwrap();
        finished
    }

    async fn state_and_result(pool: &PgPool, job: Uuid) -> (String, Option<String>) {
        sqlx::query_as("SELECT state::text, result::text FROM jobs WHERE id = $1")
            .bind(job)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    fn passed_at(position: i32) -> CaseReport {
        CaseReport {
            position,
            verdict: Verdict::Passed,
            actual: "3\n".to_string(),
            truncated: false,
        }
    }

    fn tested(name: &str, result: TestResult) -> TestReport {
        TestReport {
            name: name.parse().unwrap(),
            result,
        }
    }

    async fn report_as_judge(pool: &PgPool, job: Uuid, report: &CaseReport) -> Claim {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let reported = report_case(&mut transaction, job, report).await.unwrap();
        transaction.commit().await.unwrap();
        reported
    }

    async fn reported_cases(pool: &PgPool, job: Uuid) -> Vec<(i32, String)> {
        sqlx::query_as(
            "SELECT position, verdict::text FROM job_cases WHERE job = $1 ORDER BY position",
        )
        .bind(job)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn schedule_sum(pool: &PgPool, closes_in: &str) {
        sqlx::query(
            "INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200', 'sum', now() - interval '1 day', now() + $1::interval)",
        )
        .bind(closes_in)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn save_draft(pool: &PgPool, author: &str, source: &str) {
        save_draft_in(pool, "sum", author, source).await;
    }

    async fn save_draft_in(pool: &PgPool, activity: &str, author: &str, source: &str) {
        let code = json!({
            "type": "code",
            "language_pack": "python",
            "files": [{"path": "main.py", "source": source}],
        });
        save_work_in(pool, activity, author, code).await;
    }

    async fn save_work_in(pool: &PgPool, activity: &str, author: &str, work: Value) {
        sqlx::query(
            r#"
                INSERT INTO drafts (author, space, activity, exercise, revision, work)
                VALUES ($1, 'log200', $2, 'sum', 1, $3::text::jsonb)
            "#,
        )
        .bind(account(pool, author).await.uuid())
        .bind(activity)
        .bind(work.to_string())
        .execute(pool)
        .await
        .unwrap();
    }

    async fn enqueue_finals_as_judge(pool: &PgPool) -> i32 {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let queued = enqueue_finals(&mut transaction, courses()).await.unwrap();
        transaction.commit().await.unwrap();
        queued
    }

    #[track_caller]
    fn assert_denied(error: &sqlx::Error) {
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("42501"), "{error}"); // SQLSTATE insufficient_privilege
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn empty_queue_has_nothing_to_claim(pool: PgPool) {
        assert_eq!(claim_as_judge(&pool).await, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_oldest_first_once(pool: PgPool) {
        let first = enqueue(&pool).await;
        let second = enqueue(&pool).await;
        assert_eq!(claim_as_judge(&pool).await, Some(first));
        assert_eq!(claim_as_judge(&pool).await, Some(second));
        assert_eq!(claim_as_judge(&pool).await, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_job_holds_its_kind(pool: PgPool) {
        for kind in [JobKind::Precheck, JobKind::Check, JobKind::Final] {
            enqueue_kind(&pool, kind).await;
            assert_eq!(claimed_kind(&pool).await, kind);
        }
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_job_holds_its_release(pool: PgPool) {
        enqueue(&pool).await;
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let job = claim(&mut transaction).await.unwrap().unwrap();
        assert_eq!(job.release, "abc123");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn job_release_is_a_hash(pool: PgPool) {
        let error = sqlx::query(
            r#"
                INSERT INTO jobs (contract, release, space, activity, exercise, work, author)
                VALUES (1, '../abc123', 'log200', 'sum', 'sum', '{"type":"choice","selected":[1]}', $1)
            "#,
        )
        .bind(account(&pool, "etudiant1").await.uuid())
        .execute(&pool)
        .await
        .unwrap_err();
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("23514"), "{error}"); // SQLSTATE check_violation
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn missing_kind_is_a_check(pool: PgPool) {
        enqueue(&pool).await;
        assert_eq!(claimed_kind(&pool).await, JobKind::Check);
    }

    // The judge reads the schedule of the job's author (ADR-0020)
    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_job_holds_its_author(pool: PgPool) {
        enqueue(&pool).await;
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let job = claim(&mut transaction).await.unwrap().unwrap();
        assert_eq!(job.author, account(&pool, "etudiant1").await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_job_holds_its_work(pool: PgPool) {
        enqueue(&pool).await;
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let job = claim(&mut transaction).await.unwrap().unwrap();
        let work: Value = serde_json::from_str(&job.work).unwrap();
        assert_eq!(
            work,
            json!({
                "type": "code",
                "language_pack": "python",
                "files": [{"path": "main.py", "source": "print(0)"}],
            })
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn precheck_must_be_code(pool: PgPool) {
        let precheck = enqueue_choice(&pool, JobKind::Precheck).await;
        assert!(precheck.is_err());
        let check = enqueue_choice(&pool, JobKind::Check).await;
        assert!(check.is_ok());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn concurrent_judges_skip_a_locked_job(pool: PgPool) {
        let first = enqueue(&pool).await;
        let second = enqueue(&pool).await;
        let mut holding = begin_as(&pool, AS_JUDGE).await;
        let held = claim(&mut holding).await.unwrap().map(|job| job.id);
        // Without SKIP LOCKED, this waits for `holding` to end
        let other = time::timeout(Duration::from_secs(5), claim_as_judge(&pool))
            .await
            .expect("blocked behind a locked job");
        assert_eq!(held, Some(first));
        assert_eq!(other, Some(second));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judge_cannot_touch_jobs(pool: PgPool) {
        enqueue(&pool).await;
        for statement in [
            "SELECT work FROM jobs",
            "UPDATE jobs SET state = 'failed', finished_at = now()",
        ] {
            let mut transaction = begin_as(&pool, AS_JUDGE).await;
            let error = sqlx::query(statement)
                .execute(&mut *transaction)
                .await
                .unwrap_err();
            assert_denied(&error);
        }
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_can_claim(pool: PgPool) {
        enqueue(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        assert_denied(&claim(&mut transaction).await.unwrap_err());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_job_is_finished_once(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let verdicts = [Verdict::Passed, Verdict::WrongAnswer];
        assert_eq!(finish_as_judge(&pool, job, &verdicts).await, Claim::Held);
        assert_eq!(finish_as_judge(&pool, job, &verdicts).await, Claim::Lost);
        let result = r#"{"cases": ["passed", "wrong-answer"]}"#;
        assert_eq!(
            state_and_result(&pool, job).await,
            ("done".into(), Some(result.into()))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn result_keeps_cases_not_run(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let verdicts = [Verdict::WrongAnswer, Verdict::NotRun];
        assert_eq!(finish_as_judge(&pool, job, &verdicts).await, Claim::Held);
        let result = r#"{"cases": ["wrong-answer", "not-run"]}"#;
        assert_eq!(
            state_and_result(&pool, job).await,
            ("done".into(), Some(result.into()))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn test_report_is_checked(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let report = async |name: &str, verdict: &str, message: Option<&str>| {
            let mut transaction = begin_as(&pool, AS_JUDGE).await;
            sqlx::query_scalar::<_, bool>("SELECT report_test($1, 0, $2, $3::case_verdict, $4)")
                .bind(job)
                .bind(name)
                .bind(verdict)
                .bind(message)
                .fetch_one(&mut *transaction)
                .await
        };
        let message = Some("Expected 7 Was 0");
        assert!(report("test_add", "failed", message).await.unwrap());
        for (name, verdict, message) in [
            ("test_add", "wrong-answer", None),
            ("test_add", "wrong-format", None),
            ("test_add", "failed", None),
            ("test_add", "passed", Some("x")),
            ("a b", "passed", None),
        ] {
            let reported = report(name, verdict, message).await;
            assert!(reported.is_err(), "{name} {verdict} {message:?}");
        }
        let failed = CaseReport {
            verdict: Verdict::Failed,
            ..passed_at(1)
        };
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        assert!(report_case(&mut transaction, job, &failed).await.is_err());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn test_report_keeps_name(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let message = "Expected 7 Was 0".to_string();
        let failed = tested("test_add", TestResult::Failed(message));
        let passed = tested("test_sub", TestResult::Passed);
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        for (position, report) in [(0, &failed), (1, &passed)] {
            let reported = report_test(&mut transaction, job, position, report).await;
            assert_eq!(reported.unwrap(), Claim::Held);
        }
        transaction.commit().await.unwrap();
        let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT name, verdict::text, message FROM job_cases WHERE job = $1 ORDER BY position",
        )
        .bind(job)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            rows,
            [
                (
                    "test_add".to_string(),
                    "failed".to_string(),
                    Some("Expected 7 Was 0".to_string())
                ),
                ("test_sub".to_string(), "passed".to_string(), None),
            ]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn result_keeps_each_test(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let reports = [
            tested("test_a", TestResult::Passed),
            tested("test_b", TestResult::Failed("Expected 7 Was 0".to_string())),
            tested("test_c", TestResult::NotRun),
        ];
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        assert_eq!(
            finish_tests(&mut transaction, job, &reports).await.unwrap(),
            Claim::Held
        );
        transaction.commit().await.unwrap();
        let (state, result) = state_and_result(&pool, job).await;
        assert_eq!(state, "done");
        assert_eq!(
            serde_json::from_str::<Value>(&result.unwrap()).unwrap(),
            json!({
                "cases": ["passed", "failed", "not-run"],
                "tests": [
                    {"name": "test_a", "verdict": "passed"},
                    {"name": "test_b", "verdict": "failed", "message": "Expected 7 Was 0"},
                    {"name": "test_c", "verdict": "not-run"}
                ]
            })
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_finishes_tests(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        let reports = [tested("test_a", TestResult::Passed)];
        let error = finish_tests(&mut transaction, job, &reports)
            .await
            .unwrap_err();
        assert_denied(&error);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn case_not_run_is_never_reported(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let not_run = CaseReport {
            verdict: Verdict::NotRun,
            ..passed_at(0)
        };
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let error = report_case(&mut transaction, job, &not_run)
            .await
            .unwrap_err();
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("23514"), "{error}"); // SQLSTATE check_violation
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn waiting_job_cannot_be_finished(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(
            finish_as_judge(&pool, job, &[Verdict::Passed]).await,
            Claim::Lost
        );
        assert_eq!(state_and_result(&pool, job).await, ("waiting".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn job_without_verdict_is_not_finished(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(finish_as_judge(&pool, job, &[]).await, Claim::Lost);
        assert_eq!(state_and_result(&pool, job).await, ("running".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_can_finish(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        let error = finish(&mut transaction, job, &[Verdict::Passed])
            .await
            .unwrap_err();
        assert_denied(&error);
    }

    async fn enqueue_choice(pool: &PgPool, kind: JobKind) -> sqlx::Result<Uuid> {
        sqlx::query_scalar(
            r#"
                INSERT INTO jobs (contract, release, kind, space, activity, exercise, work, author)
                VALUES (1, 'abc123', $1, 'log200', 'quiz', 'quiz', '{"type":"choice","selected":[1]}', $2)
                RETURNING id
            "#,
        )
        .bind(kind)
        .bind(account(pool, "etudiant1").await.uuid())
        .fetch_one(pool)
        .await
    }

    async fn enqueue_final(pool: &PgPool) -> Uuid {
        enqueue_choice(pool, JobKind::Final).await.unwrap()
    }

    async fn finish_choice_as_judge(pool: &PgPool, job: Uuid, score: u8) -> Claim {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let finished = finish_choice(&mut transaction, job, score).await.unwrap();
        transaction.commit().await.unwrap();
        finished
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn final_job_keeps_its_choice_score(pool: PgPool) {
        let job = enqueue_final(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(finish_choice_as_judge(&pool, job, 75).await, Claim::Held);
        assert_eq!(finish_choice_as_judge(&pool, job, 75).await, Claim::Lost);
        assert_eq!(
            state_and_result(&pool, job).await,
            ("done".into(), Some(r#"{"score": 75}"#.into()))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn check_job_keeps_its_score(pool: PgPool) {
        let job = enqueue_choice(&pool, JobKind::Check).await.unwrap();
        claim_as_judge(&pool).await;
        assert_eq!(finish_choice_as_judge(&pool, job, 100).await, Claim::Held);
        assert_eq!(
            state_and_result(&pool, job).await,
            ("done".into(), Some(r#"{"score": 100}"#.into()))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn code_job_cannot_be_scored(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(finish_choice_as_judge(&pool, job, 100).await, Claim::Lost);
        assert_eq!(state_and_result(&pool, job).await, ("running".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn choice_score_above_100_is_refused(pool: PgPool) {
        let job = enqueue_final(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(finish_choice_as_judge(&pool, job, 101).await, Claim::Lost);
        assert_eq!(state_and_result(&pool, job).await, ("running".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_can_score(pool: PgPool) {
        let job = enqueue_final(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        let error = finish_choice(&mut transaction, job, 100).await.unwrap_err();
        assert_denied(&error);
    }

    async fn fail_as_judge(pool: &PgPool, job: Uuid) -> Claim {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let failed = fail(&mut transaction, job).await.unwrap();
        transaction.commit().await.unwrap();
        failed
    }

    async fn expire(pool: &PgPool, job: Uuid) {
        sqlx::query("UPDATE jobs SET enqueued_at = enqueued_at - interval '1 hour', claimed_at = claimed_at - interval '1 hour', renewed_at = renewed_at - interval '1 hour' WHERE id = $1")
            .bind(job)
            .execute(pool)
            .await
            .unwrap();
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claimed_job_fails_once(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(fail_as_judge(&pool, job).await, Claim::Held);
        assert_eq!(fail_as_judge(&pool, job).await, Claim::Lost);
        assert_eq!(state_and_result(&pool, job).await, ("failed".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn waiting_job_cannot_fail(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(fail_as_judge(&pool, job).await, Claim::Lost);
        assert_eq!(state_and_result(&pool, job).await, ("waiting".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_can_fail(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        assert_denied(&fail(&mut transaction, job).await.unwrap_err());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn leased_job_is_not_reclaimed(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(claim_as_judge(&pool).await, Some(job));
        assert_eq!(claim_as_judge(&pool).await, None);
        assert_eq!(state_and_result(&pool, job).await, ("running".into(), None));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn abandoned_job_is_reclaimed_first(pool: PgPool) {
        let abandoned = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let newer = enqueue(&pool).await;
        expire(&pool, abandoned).await;
        assert_eq!(claim_as_judge(&pool).await, Some(abandoned));
        assert_eq!(claim_as_judge(&pool).await, Some(newer));
    }

    async fn renew_as_judge(pool: &PgPool, job: Uuid) -> Claim {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let renewed = renew(&mut transaction, job).await.unwrap();
        transaction.commit().await.unwrap();
        renewed
    }

    async fn claimed_at(pool: &PgPool, job: Uuid) -> OffsetDateTime {
        sqlx::query_scalar("SELECT claimed_at FROM jobs WHERE id = $1")
            .bind(job)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn renewed_job_is_not_reclaimed(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        expire(&pool, job).await;
        let claimed = claimed_at(&pool, job).await;
        assert_eq!(renew_as_judge(&pool, job).await, Claim::Held);
        assert_eq!(claim_as_judge(&pool).await, None);
        assert_eq!(claimed_at(&pool, job).await, claimed);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_running_job_renews(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(renew_as_judge(&pool, job).await, Claim::Lost);
        claim_as_judge(&pool).await;
        finish_as_judge(&pool, job, &[Verdict::Passed]).await;
        assert_eq!(renew_as_judge(&pool, job).await, Claim::Lost);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_can_renew(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        assert_denied(&renew(&mut transaction, job).await.unwrap_err());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn long_work_keeps_its_job(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut lease = pool.acquire().await.unwrap();
        let work = async {
            expire(&pool, job).await;
            time::sleep(Duration::from_millis(500)).await;
            claim_as_judge(&pool).await
        };
        let period = Duration::from_millis(50);
        let reclaimed = leased(&mut lease, job, period, work).await.unwrap();
        assert_eq!(reclaimed, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn job_abandoned_three_times_fails(pool: PgPool) {
        let job = enqueue(&pool).await;
        for _ in 0..3 {
            assert_eq!(claim_as_judge(&pool).await, Some(job));
            expire(&pool, job).await;
        }
        assert_eq!(claim_as_judge(&pool).await, None);
        assert_eq!(state_and_result(&pool, job).await, ("failed".into(), None));
    }
    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn running_job_reports_its_cases(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(
            report_as_judge(&pool, job, &passed_at(0)).await,
            Claim::Held
        );
        assert_eq!(
            report_as_judge(&pool, job, &passed_at(1)).await,
            Claim::Held
        );
        assert_eq!(
            reported_cases(&pool, job).await,
            [(0, "passed".to_string()), (1, "passed".to_string())]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn wrong_format_is_kept(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let format = CaseReport {
            verdict: Verdict::WrongFormat,
            ..passed_at(0)
        };
        assert_eq!(report_as_judge(&pool, job, &format).await, Claim::Held);
        assert_eq!(
            finish_as_judge(&pool, job, &[Verdict::WrongFormat]).await,
            Claim::Held
        );
        assert_eq!(
            reported_cases(&pool, job).await,
            [(0, "wrong-format".to_string())]
        );
        let (state, result) = state_and_result(&pool, job).await;
        assert_eq!(state, "done");
        assert_eq!(
            serde_json::from_str::<Value>(&result.unwrap()).unwrap(),
            json!({"cases": ["wrong-format"]})
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn case_reported_twice_keeps_last(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let wrong = CaseReport {
            verdict: Verdict::WrongAnswer,
            ..passed_at(0)
        };
        assert_eq!(report_as_judge(&pool, job, &wrong).await, Claim::Held);
        assert_eq!(
            report_as_judge(&pool, job, &passed_at(0)).await,
            Claim::Held
        );
        assert_eq!(
            reported_cases(&pool, job).await,
            [(0, "passed".to_string())]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_a_running_job_reports(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(
            report_as_judge(&pool, job, &passed_at(0)).await,
            Claim::Lost
        );

        claim_as_judge(&pool).await;
        assert_eq!(
            finish_as_judge(&pool, job, &[Verdict::Passed]).await,
            Claim::Held
        );
        assert_eq!(
            report_as_judge(&pool, job, &passed_at(0)).await,
            Claim::Lost
        );

        assert_eq!(reported_cases(&pool, job).await, []);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_can_report(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        let error = report_case(&mut transaction, job, &passed_at(0))
            .await
            .unwrap_err();
        assert_denied(&error);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judge_cannot_touch_case_rows(pool: PgPool) {
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let error = sqlx::query("SELECT actual FROM job_cases")
            .execute(&mut *transaction)
            .await
            .unwrap_err();
        assert_denied(&error);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn reclaimed_job_loses_its_cases(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        report_as_judge(&pool, job, &passed_at(0)).await;
        expire(&pool, job).await;
        assert_eq!(claim_as_judge(&pool).await, Some(job));
        assert_eq!(reported_cases(&pool, job).await, []);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn claiming_keeps_other_jobs_cases(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        report_as_judge(&pool, job, &passed_at(0)).await;
        claim_as_judge(&pool).await;
        assert_eq!(
            reported_cases(&pool, job).await,
            [(0, "passed".to_string())]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn a_case_is_deleted_with_its_job(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        report_as_judge(&pool, job, &passed_at(0)).await;
        sqlx::query("DELETE FROM jobs WHERE id = $1")
            .bind(job)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(reported_cases(&pool, job).await, []);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn reclaimed_job_can_still_finish(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        expire(&pool, job).await;
        claim_as_judge(&pool).await;
        assert_eq!(
            finish_as_judge(&pool, job, &[Verdict::Passed]).await,
            Claim::Held
        );
        assert_eq!(
            finish_as_judge(&pool, job, &[Verdict::Passed]).await,
            Claim::Lost
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn a_closed_draft_becomes_one_final_job(pool: PgPool) {
        schedule_sum(&pool, "-1 minute").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        save_draft(&pool, "etudiant2", "").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 1);
        assert_eq!(enqueue_finals_as_judge(&pool).await, 0);
        let on_time: bool = sqlx::query_scalar(
            "SELECT jobs.enqueued_at = drafts.saved_at FROM jobs JOIN drafts USING (author)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(on_time);
        assert_eq!(claimed_kind(&pool).await, JobKind::Final);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn final_job_holds_active_release(pool: PgPool) {
        schedule_sum(&pool, "-1 minute").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        enqueue_finals_as_judge(&pool).await;
        let release: String = sqlx::query_scalar("SELECT release FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(release, "abc123");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn each_activity_gets_its_final(pool: PgPool) {
        schedule_sum(&pool, "-1 minute").await;
        sqlx::query("INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200', 'weekly', now() - interval '1 day', now() - interval '1 minute')")
            .execute(&pool)
            .await
            .unwrap();
        save_draft_in(&pool, "sum", "etudiant1", "print(1)").await;
        save_draft_in(&pool, "weekly", "etudiant1", "print(2)").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 2);
    }

    async fn closed_draft_in(pool: &PgPool, activity: &str) {
        sqlx::query("INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200', $1, now() - interval '1 day', now() - interval '1 minute')")
            .bind(activity)
            .execute(pool)
            .await
            .unwrap();
        save_draft_in(pool, activity, "etudiant1", "print(1)").await;
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn timed_row_gets_final(pool: PgPool) {
        sqlx::query("INSERT INTO schedules (space, activity, opens_at) VALUES ('log200', 'quiz', now() - interval '2 hours')")
            .execute(&pool)
            .await
            .unwrap();
        save_draft_in(&pool, "quiz", "etudiant1", "print(1)").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 1);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn accommodated_author_waits(pool: PgPool) {
        sqlx::query("INSERT INTO schedules (space, activity, opens_at) VALUES ('log200', 'quiz', now() - interval '70 minutes')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO accommodations (space, account, extra_numerator, extra_denominator) VALUES ('log200', $1, 1, 2)")
            .bind(account(&pool, "etudiant1").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        save_draft_in(&pool, "quiz", "etudiant1", "print(1)").await;
        save_draft_in(&pool, "quiz", "etudiant2", "print(2)").await;
        enqueue_finals_as_judge(&pool).await;
        assert_eq!(final_authors(&pool).await, ["etudiant2"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn practice_gets_no_final(pool: PgPool) {
        closed_draft_in(&pool, "drill").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 0);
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

    async fn final_release(pool: &PgPool) -> String {
        sqlx::query_scalar("SELECT release FROM jobs WHERE kind = 'final'")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn final_follows_pinned_release(pool: PgPool) {
        closed_draft_in(&pool, "drill").await;
        pin(&pool, "drill", None, "def456").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 1);
        assert_eq!(final_release(&pool).await, "def456");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn group_final_follows_its_pin(pool: PgPool) {
        join_g01(&pool, "etudiant1").await;
        schedule_for(&pool, Some("g01"), None, "-1 minute").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        pin(&pool, "sum", None, "abc123").await;
        pin(&pool, "sum", Some("g01"), "def456").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 1);
        assert_eq!(final_release(&pool).await, "def456");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_activity_no_final(pool: PgPool) {
        closed_draft_in(&pool, "ghost").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unpublished_course_no_final(pool: PgPool) {
        closed_draft_in(&pool, "sum").await;
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let courses = courses().join("unpublished");
        assert_eq!(enqueue_finals(&mut transaction, &courses).await.unwrap(), 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn an_open_draft_is_not_final(pool: PgPool) {
        schedule_sum(&pool, "1 hour").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn choice_draft_becomes_final(pool: PgPool) {
        schedule_sum(&pool, "-1 minute").await;
        let picked = json!({"type": "choice", "selected": [1]});
        save_work_in(&pool, "sum", "etudiant1", picked.clone()).await;
        let blank = json!({"type": "choice", "selected": []});
        save_work_in(&pool, "sum", "etudiant2", blank).await;
        assert_eq!(enqueue_finals_as_judge(&pool).await, 1);
        let mut transaction = begin_as(&pool, AS_JUDGE).await;
        let job = claim(&mut transaction).await.unwrap().unwrap();
        assert_eq!(job.activity, "sum");
        assert_eq!(serde_json::from_str::<Value>(&job.work).unwrap(), picked);
    }

    async fn schedule_for(
        pool: &PgPool,
        group: Option<&str>,
        student: Option<&str>,
        closes_in: &str,
    ) {
        let account = match student {
            Some(student) => Some(account(pool, student).await.uuid()),
            None => None,
        };
        sqlx::query(
            "INSERT INTO schedules (space, activity, group_id, account, opens_at, closes_at) VALUES ('log200', 'sum', $1, $2, now() - interval '1 day', now() + $3::interval)",
        )
        .bind(group)
        .bind(account)
        .bind(closes_in)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn join_g01(pool: &PgPool, student: &str) {
        sqlx::query("INSERT INTO groups VALUES ('log200', 'g01') ON CONFLICT DO NOTHING")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO group_members VALUES ('log200', $1, 'g01')")
            .bind(account(pool, student).await.uuid())
            .execute(pool)
            .await
            .unwrap();
    }

    async fn final_authors(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar(
            r#"
                SELECT subject FROM jobs JOIN identities ON identities.account = jobs.author
                WHERE kind = 'final' ORDER BY subject
            "#,
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn closed_group_gets_final(pool: PgPool) {
        join_g01(&pool, "etudiant1").await;
        schedule_for(&pool, Some("g01"), None, "-1 minute").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        enqueue_finals_as_judge(&pool).await;
        assert_eq!(final_authors(&pool).await, ["etudiant1"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn open_extension_waits(pool: PgPool) {
        schedule_sum(&pool, "-1 minute").await;
        schedule_for(&pool, None, Some("etudiant1"), "1 hour").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        save_draft(&pool, "etudiant2", "print(2)").await;
        enqueue_finals_as_judge(&pool).await;
        assert_eq!(final_authors(&pool).await, ["etudiant2"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn closed_extension_gets_final(pool: PgPool) {
        schedule_sum(&pool, "1 hour").await;
        schedule_for(&pool, None, Some("etudiant1"), "-1 minute").await;
        save_draft(&pool, "etudiant1", "print(1)").await;
        save_draft(&pool, "etudiant2", "print(2)").await;
        enqueue_finals_as_judge(&pool).await;
        assert_eq!(final_authors(&pool).await, ["etudiant1"]);
    }

    fn failed_build() -> BuildReport {
        BuildReport::Failed {
            diagnostics: "main.c:3: error".to_owned(),
            truncated: false,
        }
    }

    async fn report_build_as_judge(pool: &PgPool, job: Uuid, report: &BuildReport) -> Claim {
        let mut transaction = begin_as(pool, AS_JUDGE).await;
        let reported = report_build(&mut transaction, job, report).await.unwrap();
        transaction.commit().await.unwrap();
        reported
    }

    async fn reported_build(pool: &PgPool, job: Uuid) -> Option<(String, Option<String>)> {
        sqlx::query_as("SELECT outcome::text, diagnostics FROM job_builds WHERE job = $1")
            .bind(job)
            .fetch_optional(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn running_job_reports_build(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(
            report_build_as_judge(&pool, job, &BuildReport::TimedOut).await,
            Claim::Held
        );
        assert_eq!(
            report_build_as_judge(&pool, job, &failed_build()).await,
            Claim::Held
        );
        assert_eq!(
            reported_build(&pool, job).await,
            Some(("failed".into(), Some("main.c:3: error".into())))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn timed_out_build_says_nothing(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        assert_eq!(
            report_build_as_judge(&pool, job, &BuildReport::TimedOut).await,
            Claim::Held
        );
        assert_eq!(
            reported_build(&pool, job).await,
            Some(("timed-out".into(), None))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn build_row_is_checked(pool: PgPool) {
        let job = enqueue(&pool).await;
        for (outcome, diagnostics, truncated) in [
            ("timed-out", Some("x"), Some(false)),
            ("failed", None, None),
            ("built", Some("x"), None),
        ] {
            let error =
                sqlx::query("INSERT INTO job_builds VALUES ($1, $2::build_outcome, $3, $4)")
                    .bind(job)
                    .bind(outcome)
                    .bind(diagnostics)
                    .bind(truncated)
                    .execute(&pool)
                    .await
                    .unwrap_err();
            let code = error.as_database_error().and_then(|error| error.code());
            assert_eq!(code.as_deref(), Some("23514"), "{outcome}");
        }
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_running_job_builds(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(
            report_build_as_judge(&pool, job, &failed_build()).await,
            Claim::Lost
        );

        claim_as_judge(&pool).await;
        assert_eq!(
            finish_as_judge(&pool, job, &[Verdict::Passed]).await,
            Claim::Held
        );
        assert_eq!(
            report_build_as_judge(&pool, job, &failed_build()).await,
            Claim::Lost
        );

        assert_eq!(reported_build(&pool, job).await, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn only_the_judge_reports_build(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        let mut transaction = begin_as(&pool, AS_API).await;
        let error = report_build(&mut transaction, job, &failed_build())
            .await
            .unwrap_err();
        assert_denied(&error);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn reclaimed_job_loses_build(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim_as_judge(&pool).await;
        report_build_as_judge(&pool, job, &failed_build()).await;
        expire(&pool, job).await;
        assert_eq!(claim_as_judge(&pool).await, Some(job));
        assert_eq!(reported_build(&pool, job).await, None);
    }
}
