//! Verdict of one test case (ADR-0011, ADR-0014)

#[derive(sqlx::Type, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "kebab-case"))]
#[sqlx(type_name = "case_verdict", rename_all = "kebab-case")]
pub enum Verdict {
    Passed,
    WrongAnswer,
    WrongFormat,
    Failed,
    Crashed,
    TimedOut,
    NotRun,
}
