//! A program sent to be judged, and the run the queue made of it

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::{Id, Work};

/// What a student can ask for (ADR-0040). A final submission is not one, because only the platform makes it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RunKind {
    Precheck,
    #[default]
    Check,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct Submission {
    pub space: Id,
    pub activity: Id,
    pub exercise: Id,
    pub work: Work,
    #[serde(default)]
    #[ts(as = "Option<RunKind>", optional)]
    pub kind: RunKind,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct Submitted {
    pub id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn submission(kind: Option<&str>) -> serde_json::Result<Submission> {
        let mut body = json!({
            "space": "log200",
            "activity": "sum",
            "exercise": "sum",
            "work": {
                "type": "code",
                "language_pack": "python",
                "files": [{"path": "main.py", "source": "print(0)"}],
            },
        });
        if let Some(kind) = kind {
            body["kind"] = json!(kind);
        }
        serde_json::from_value(body)
    }

    #[test]
    fn kind_is_precheck_or_check() {
        assert_eq!(
            submission(Some("precheck")).unwrap().kind,
            RunKind::Precheck
        );
        assert_eq!(submission(Some("check")).unwrap().kind, RunKind::Check);
    }

    #[test]
    fn missing_kind_is_a_check() {
        assert_eq!(submission(None).unwrap().kind, RunKind::Check);
    }

    #[test]
    fn carries_its_work() {
        let work = submission(None).unwrap().work;
        assert_eq!(
            serde_json::to_value(&work).unwrap(),
            json!({"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]})
        );
    }

    #[test]
    fn files_belong_to_work() {
        let body = json!({"space": "log200", "exercise": "sum", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]});
        assert!(serde_json::from_value::<Submission>(body).is_err());
    }

    #[test]
    fn final_cannot_be_requested() {
        assert!(submission(Some("final")).is_err());
    }
}
