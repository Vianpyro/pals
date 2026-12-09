//! An activity's grade, out of 100 (ADR-0044)

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, PartialEq, Serialize, TS)]
#[serde(tag = "status", content = "grade", rename_all = "kebab-case")]
#[ts(export)]
pub enum Grade {
    /// Practice: no grading rule, so no final submission (ADR-0044)
    Ungraded,
    /// No final submission at all: maybe excused, so never a 0
    Absent,
    /// A final is still queued, or the judge failed it (ADR-0043)
    Pending,
    /// Out of 100
    Graded(f64),
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn graded_carries_its_grade() {
        assert_eq!(
            serde_json::to_value(Grade::Graded(75.0)).unwrap(),
            json!({ "status": "graded", "grade": 75.0 })
        );
    }

    #[test]
    fn other_statuses_stand_alone() {
        for (grade, status) in [
            (Grade::Ungraded, "ungraded"),
            (Grade::Absent, "absent"),
            (Grade::Pending, "pending"),
        ] {
            assert_eq!(
                serde_json::to_value(grade).unwrap(),
                json!({ "status": status })
            );
        }
    }
}
