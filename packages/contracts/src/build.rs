//! A run's compilation, reported before its first case (ADR-0030)

use serde::Serialize;
use ts_rs::TS;
use uuid::Uuid;

/// What the compiler said: its warnings on a build, its errors on a failure (ADR-0042)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
#[ts(export)]
pub enum BuildOutcome {
    Built {
        diagnostics: String,
        truncated: bool,
    },
    Failed {
        diagnostics: String,
        truncated: bool,
    },
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BuildResult {
    pub run: Uuid,
    #[serde(flatten)]
    pub outcome: BuildOutcome,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_run_and_outcome() {
        let failed = BuildResult {
            run: Uuid::nil(),
            outcome: BuildOutcome::Failed {
                diagnostics: "main.c:3: error".to_owned(),
                truncated: false,
            },
        };
        assert_eq!(
            serde_json::to_value(failed).unwrap(),
            json!({
                "run": "00000000-0000-0000-0000-000000000000",
                "outcome": "failed",
                "diagnostics": "main.c:3: error",
                "truncated": false
            })
        );
        let timed_out = BuildResult {
            run: Uuid::nil(),
            outcome: BuildOutcome::TimedOut,
        };
        assert_eq!(
            serde_json::to_value(timed_out).unwrap(),
            json!({ "run": "00000000-0000-0000-0000-000000000000", "outcome": "timed-out" })
        );
    }
}
