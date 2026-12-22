//! One visible case of a run, reported as soon as it ends (ADR-0030)

use serde::Serialize;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CaseVerdict {
    Passed,
    WrongAnswer,
    WrongFormat,
    Crashed,
    TimedOut,
}

/// A unit test's verdict. Only a failed assertion has a message (ADR-0045)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "verdict", rename_all = "kebab-case")]
#[ts(export)]
pub enum TestOutcome {
    Passed,
    Failed { message: String },
    Crashed,
    TimedOut,
}

/// What a student sees of a case, a program's output or a unit test's result (ADR-0045)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum CaseOutcome {
    Output {
        verdict: CaseVerdict,
        actual: String,
        truncated: bool,
    },
    Test {
        name: String,
        #[serde(flatten)]
        outcome: TestOutcome,
    },
}

/// Its position in a run is its index in the exercise's published list
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VisibleCase {
    pub title: Option<String>,
    pub input: String,
    pub expected: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CaseResult {
    pub run: Uuid,
    pub position: u32,
    #[serde(flatten)]
    pub outcome: CaseOutcome,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn shown(outcome: CaseOutcome) -> Value {
        let case = CaseResult {
            run: Uuid::nil(),
            position: 2,
            outcome,
        };
        serde_json::to_value(case).unwrap()
    }

    #[test]
    fn serializes_run_and_position() {
        let outcome = CaseOutcome::Output {
            verdict: CaseVerdict::WrongAnswer,
            actual: "3\n".to_owned(),
            truncated: false,
        };
        assert_eq!(
            shown(outcome),
            json!({
                "run": "00000000-0000-0000-0000-000000000000",
                "position": 2,
                "kind": "output",
                "verdict": "wrong-answer",
                "actual": "3\n",
                "truncated": false
            })
        );
    }

    #[test]
    fn wrong_format_is_kebab_case() {
        assert_eq!(
            serde_json::to_value(CaseVerdict::WrongFormat).unwrap(),
            json!("wrong-format")
        );
    }

    #[test]
    fn test_shows_name_and_message() {
        let outcome = TestOutcome::Failed {
            message: "Expected 7 Was 0".to_owned(),
        };
        let test = |outcome| CaseOutcome::Test {
            name: "test_add".to_owned(),
            outcome,
        };
        assert_eq!(
            shown(test(outcome)),
            json!({
                "run": "00000000-0000-0000-0000-000000000000",
                "position": 2,
                "kind": "test",
                "name": "test_add",
                "verdict": "failed",
                "message": "Expected 7 Was 0"
            })
        );
        assert_eq!(
            shown(test(TestOutcome::TimedOut)),
            json!({
                "run": "00000000-0000-0000-0000-000000000000",
                "position": 2,
                "kind": "test",
                "name": "test_add",
                "verdict": "timed-out"
            })
        );
    }
}
