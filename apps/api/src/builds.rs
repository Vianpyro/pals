//! The compilation of a student's runs, reported before their first case (ADR-0030)
use axum::http::StatusCode;
use contracts::{AccountId, BuildOutcome, BuildResult};
use sqlx::PgPool;
use uuid::Uuid;

use super::runs::internal_error;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "build_outcome", rename_all = "kebab-case")]
enum Outcome {
    Built,
    Failed,
    TimedOut,
}

/// A row of `job_builds`
struct Row {
    run: Uuid,
    outcome: Outcome,
    diagnostics: Option<String>,
    truncated: Option<bool>,
}

fn build(row: Row) -> Result<BuildResult, StatusCode> {
    let outcome = match (row.outcome, row.diagnostics, row.truncated) {
        (Outcome::Built, Some(diagnostics), Some(truncated)) => BuildOutcome::Built {
            diagnostics,
            truncated,
        },
        (Outcome::Failed, Some(diagnostics), Some(truncated)) => BuildOutcome::Failed {
            diagnostics,
            truncated,
        },
        (Outcome::TimedOut, None, None) => BuildOutcome::TimedOut,
        _ => {
            return Err(internal_error(
                "build",
                "diagnostics do not match the outcome",
            ));
        }
    };
    Ok(BuildResult {
        run: row.run,
        outcome,
    })
}

pub(super) async fn one(
    pool: &PgPool,
    run: Uuid,
    author: AccountId,
) -> Result<Option<BuildResult>, StatusCode> {
    sqlx::query_as!(
        Row,
        r#"
            SELECT job AS run, outcome AS "outcome: Outcome", diagnostics, truncated
            FROM job_builds JOIN runs ON runs.id = job_builds.job
            WHERE job_builds.job = $1 AND runs.author = $2
        "#,
        run,
        author.uuid()
    )
    .fetch_optional(pool)
    .await
    .map_err(|error| internal_error("build", error))?
    .map(build)
    .transpose()
}

pub(super) async fn of(pool: &PgPool, runs: &[Uuid]) -> Result<Vec<BuildResult>, StatusCode> {
    sqlx::query_as!(
        Row,
        r#"
            SELECT job AS run, outcome AS "outcome: Outcome", diagnostics, truncated
            FROM job_builds WHERE job = ANY($1)
        "#,
        runs
    )
    .fetch_all(pool)
    .await
    .map_err(|error| internal_error("builds", error))?
    .into_iter()
    .map(build)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(outcome: Outcome, diagnostics: Option<&str>) -> Row {
        Row {
            run: Uuid::nil(),
            outcome,
            diagnostics: diagnostics.map(str::to_owned),
            truncated: diagnostics.map(|_| false),
        }
    }

    #[test]
    fn outcomes_keep_their_meaning() {
        let shown = |outcome, diagnostics| build(row(outcome, diagnostics)).unwrap().outcome;
        assert_eq!(
            shown(Outcome::Built, Some("warning")),
            BuildOutcome::Built {
                diagnostics: "warning".to_owned(),
                truncated: false
            }
        );
        assert_eq!(
            shown(Outcome::Failed, Some("error")),
            BuildOutcome::Failed {
                diagnostics: "error".to_owned(),
                truncated: false
            }
        );
        assert_eq!(shown(Outcome::TimedOut, None), BuildOutcome::TimedOut);
    }

    #[test]
    fn broken_build_row_is_a_500() {
        for broken in [
            row(Outcome::Built, None),
            row(Outcome::Failed, None),
            row(Outcome::TimedOut, Some("x")),
            Row {
                truncated: None,
                ..row(Outcome::Failed, Some("x"))
            },
        ] {
            assert_eq!(build(broken), Err(StatusCode::INTERNAL_SERVER_ERROR));
        }
    }
}
