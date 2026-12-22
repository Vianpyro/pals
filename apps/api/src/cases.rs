//! The visible cases of a student's runs, each reported as soon as it ends (ADR-0030)

use axum::http::StatusCode;
use contracts::{AccountId, CaseOutcome, CaseResult, CaseVerdict, TestOutcome};
use sqlx::PgPool;
use uuid::Uuid;

use super::runs::internal_error;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "case_verdict", rename_all = "kebab-case")]
enum Verdict {
    Passed,
    WrongAnswer,
    WrongFormat,
    Failed,
    Crashed,
    TimedOut,
}

impl Verdict {
    fn of_output(self) -> Option<CaseVerdict> {
        match self {
            Self::Passed => Some(CaseVerdict::Passed),
            Self::WrongAnswer => Some(CaseVerdict::WrongAnswer),
            Self::WrongFormat => Some(CaseVerdict::WrongFormat),
            Self::Crashed => Some(CaseVerdict::Crashed),
            Self::TimedOut => Some(CaseVerdict::TimedOut),
            Self::Failed => None,
        }
    }

    /// Only a failed assertion has a message
    fn of_test(self, message: Option<String>) -> Option<TestOutcome> {
        match (self, message) {
            (Self::Passed, None) => Some(TestOutcome::Passed),
            (Self::Failed, Some(message)) => Some(TestOutcome::Failed { message }),
            (Self::Crashed, None) => Some(TestOutcome::Crashed),
            (Self::TimedOut, None) => Some(TestOutcome::TimedOut),
            _ => None,
        }
    }
}

/// A row of `job_cases`: a program's output, or a unit test (ADR-0045)
struct Row {
    run: Uuid,
    position: i32,
    verdict: Verdict,
    actual: Option<String>,
    truncated: Option<bool>,
    name: Option<String>,
    message: Option<String>,
}

// The table's CHECKs make every row one of the two, so a broken database is a 500, not a guess
fn case(row: Row) -> Result<CaseResult, StatusCode> {
    let position = u32::try_from(row.position).map_err(|error| internal_error("case", error))?;
    let outcome = match (row.actual, row.truncated, row.name) {
        (Some(actual), Some(truncated), None) if row.message.is_none() => {
            row.verdict.of_output().map(|verdict| CaseOutcome::Output {
                verdict,
                actual,
                truncated,
            })
        }
        (None, None, Some(name)) => row
            .verdict
            .of_test(row.message)
            .map(|outcome| CaseOutcome::Test { name, outcome }),
        _ => None,
    };
    let outcome = outcome.ok_or_else(|| internal_error("case", "neither an output nor a test"))?;
    Ok(CaseResult {
        run: row.run,
        position,
        outcome,
    })
}

pub(super) async fn one(
    pool: &PgPool,
    run: Uuid,
    position: u32,
    author: AccountId,
) -> Result<Option<CaseResult>, StatusCode> {
    let position = i32::try_from(position).map_err(|error| internal_error("case", error))?;
    sqlx::query_as!(
        Row,
        r#"
            SELECT job_cases.job AS run, position, verdict AS "verdict: Verdict", actual, truncated, name, message
            FROM job_cases JOIN runs ON runs.id = job_cases.job
            WHERE job_cases.job = $1 AND position = $2 AND runs.author = $3
        "#,
        run,
        position,
        author.uuid()
    )
    .fetch_optional(pool)
    .await
    .map_err(|error| internal_error("case", error))?
    .map(case)
    .transpose()
}

pub(super) async fn of(pool: &PgPool, runs: &[Uuid]) -> Result<Vec<CaseResult>, StatusCode> {
    sqlx::query_as!(
        Row,
        r#"
            SELECT job AS run, position, verdict AS "verdict: Verdict", actual, truncated, name, message
            FROM job_cases WHERE job = ANY($1)
            ORDER BY job, position
        "#,
        runs
    )
    .fetch_all(pool)
    .await
    .map_err(|error| internal_error("cases", error))?
    .into_iter()
    .map(case)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(verdict: Verdict) -> Row {
        Row {
            run: Uuid::nil(),
            position: 0,
            verdict,
            actual: Some("3\n".to_owned()),
            truncated: Some(false),
            name: None,
            message: None,
        }
    }

    fn test(verdict: Verdict, message: Option<&str>) -> Row {
        Row {
            actual: None,
            truncated: None,
            name: Some("test_add".to_owned()),
            message: message.map(str::to_owned),
            ..output(verdict)
        }
    }

    fn outcome(row: Row) -> CaseOutcome {
        case(row).unwrap().outcome
    }

    #[test]
    fn negative_position_is_a_500() {
        let row = Row {
            position: -1,
            ..output(Verdict::Passed)
        };
        assert_eq!(case(row), Err(StatusCode::INTERNAL_SERVER_ERROR));
    }

    #[test]
    fn verdicts_keep_their_meaning() {
        let pairs = [
            (Verdict::Passed, CaseVerdict::Passed),
            (Verdict::WrongAnswer, CaseVerdict::WrongAnswer),
            (Verdict::WrongFormat, CaseVerdict::WrongFormat),
            (Verdict::Crashed, CaseVerdict::Crashed),
            (Verdict::TimedOut, CaseVerdict::TimedOut),
        ];
        for (verdict, expected) in pairs {
            assert_eq!(
                outcome(output(verdict)),
                CaseOutcome::Output {
                    verdict: expected,
                    actual: "3\n".to_owned(),
                    truncated: false
                }
            );
        }
    }

    #[test]
    fn test_row_shows_its_test() {
        let failed = TestOutcome::Failed {
            message: "Expected 7 Was 0".to_owned(),
        };
        let pairs = [
            (test(Verdict::Passed, None), TestOutcome::Passed),
            (test(Verdict::Failed, Some("Expected 7 Was 0")), failed),
            (test(Verdict::Crashed, None), TestOutcome::Crashed),
            (test(Verdict::TimedOut, None), TestOutcome::TimedOut),
        ];
        for (row, expected) in pairs {
            assert_eq!(
                outcome(row),
                CaseOutcome::Test {
                    name: "test_add".to_owned(),
                    outcome: expected
                }
            );
        }
    }

    #[test]
    fn broken_row_is_a_500() {
        for row in [
            output(Verdict::Failed),
            Row {
                message: Some("x".to_owned()),
                ..output(Verdict::Passed)
            },
            Row {
                truncated: None,
                ..output(Verdict::Passed)
            },
            Row {
                name: Some("test_add".to_owned()),
                ..output(Verdict::Passed)
            },
            Row {
                actual: None,
                truncated: None,
                ..output(Verdict::Passed)
            },
            test(Verdict::WrongAnswer, None),
            test(Verdict::WrongFormat, None),
            test(Verdict::Failed, None),
            test(Verdict::Passed, Some("x")),
        ] {
            assert_eq!(case(row), Err(StatusCode::INTERNAL_SERVER_ERROR));
        }
    }
}
