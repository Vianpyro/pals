//! A student's runs: one followed live, and their history on an exercise, newest first (ADR-0030)

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use contracts::{AccountId, Run, RunStatus};
use sqlx::{PgPool, types::time::OffsetDateTime};
use uuid::Uuid;

use super::{gate::ExerciseKey, kind::JobKind, session::Account};

#[derive(Debug, sqlx::Type)]
#[sqlx(type_name = "job_state", rename_all = "lowercase")]
pub(super) enum JobState {
    Waiting,
    Running,
    Done,
    Replaced,
    Failed,
}

/// What the student sees of a job. None for a done job without a result, which
/// `jobs_result_when_done` forbids, so a broken database becomes a 500 rather than a guess
fn status(state: JobState, passed: Option<bool>) -> Option<RunStatus> {
    Some(match state {
        JobState::Waiting => RunStatus::Waiting,
        JobState::Running => RunStatus::Running,
        JobState::Done => RunStatus::Done { passed: passed? },
        JobState::Replaced => RunStatus::Replaced,
        JobState::Failed => RunStatus::Failed,
    })
}

pub(super) fn internal_error(context: &str, error: impl std::fmt::Display) -> StatusCode {
    eprintln!("api: {context}: {error}");
    StatusCode::INTERNAL_SERVER_ERROR
}

fn run(
    id: Uuid,
    kind: JobKind,
    state: JobState,
    passed: Option<bool>,
    enqueued_at: OffsetDateTime,
) -> Result<Run, StatusCode> {
    let status = status(state, passed)
        .ok_or_else(|| internal_error("runs", format!("job {id} is done without a result")))?;
    Ok(Run {
        id,
        kind: kind.into(),
        status,
        enqueued_at,
    })
}

pub(super) async fn one(
    pool: &PgPool,
    id: Uuid,
    author: AccountId,
) -> Result<Option<Run>, StatusCode> {
    sqlx::query!(
        r#"
            SELECT id AS "id!", kind AS "kind!: JobKind", state AS "state!: JobState", passed, enqueued_at AS "enqueued_at!"
            FROM runs WHERE id = $1 AND author = $2
        "#,
        id,
        author.uuid()
    )
    .fetch_optional(pool)
    .await
    .map_err(|error| internal_error("run", error))?
    .map(|row| run(row.id, row.kind, row.state, row.passed, row.enqueued_at))
    .transpose()
}

pub(super) async fn latest(pool: &PgPool, author: AccountId) -> Result<Vec<Run>, StatusCode> {
    sqlx::query!(
        r#"
            SELECT DISTINCT ON (space, activity, exercise)
                id AS "id!", kind AS "kind!: JobKind", state AS "state!: JobState", passed, enqueued_at AS "enqueued_at!"
                FROM runs WHERE author = $1
                ORDER BY space, activity, exercise, enqueued_at DESC, id DESC
        "#,
        author.uuid()
    )
    .fetch_all(pool)
    .await
    .map_err(|error| internal_error("latest runs", error))?
    .into_iter()
    .map(|row| run(row.id, row.kind, row.state, row.passed, row.enqueued_at))
    .collect()
}

pub(super) async fn progress(
    Account(author): Account,
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<RunStatus>, StatusCode> {
    // Someone else's job is not found rather than forbidden, because a 403 would confirm it exists
    let run = one(&pool, id, author).await?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(run.status))
}

// No gate, because these are the student's own runs and stay readable once the exercise closes
pub(super) async fn history(
    Account(author): Account,
    State(pool): State<PgPool>,
    Path(key): Path<ExerciseKey>,
) -> Result<Json<Vec<Run>>, StatusCode> {
    sqlx::query!(
        r#"
            SELECT id AS "id!", kind AS "kind!: JobKind", state AS "state!: JobState", passed, enqueued_at AS "enqueued_at!"
            FROM runs
            WHERE author = $1 AND space = $2::text AND activity = $3::text AND exercise = $4::text
            ORDER BY enqueued_at DESC, id DESC
        "#,
        author.uuid(),
        key.space.as_str(),
        key.activity.as_str(),
        key.exercise.as_str()
    )
    .fetch_all(&pool)
    .await
    .map_err(|error| internal_error("history", error))?
    .into_iter()
    .map(|row| run(row.id, row.kind, row.state, row.passed, row.enqueued_at))
    .collect::<Result<_, _>>()
    .map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::account;

    #[test]
    fn only_a_done_job_has_a_verdict() {
        assert_eq!(
            status(JobState::Done, Some(true)),
            Some(RunStatus::Done { passed: true })
        );
        assert_eq!(status(JobState::Waiting, None), Some(RunStatus::Waiting));
    }

    #[test]
    fn done_without_result_is_refused() {
        assert_eq!(status(JobState::Done, None), None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn latest_is_per_activity(pool: PgPool) {
        let author = account(&pool, "etudiant1").await;
        for activity in ["practice", "exam"] {
            sqlx::query("INSERT INTO jobs (contract, release, space, activity, exercise, work, author) VALUES (1, 'abc123', 'log200', $1, 'sum', '{}', $2)")
                .bind(activity)
                .bind(author.uuid())
                .execute(&pool)
                .await
                .unwrap();
        }
        assert_eq!(latest(&pool, author).await.unwrap().len(), 2);
    }
}
