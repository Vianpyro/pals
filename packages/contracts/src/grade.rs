//! An activity's grade, out of 100 (ADR-0044)

use serde::Serialize;
use ts_rs::TS;

use crate::{DirectoryId, Id};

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

/// A student's grade in an activity, as its staff reads it
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct StudentGrade {
    #[ts(as = "String")]
    pub account: DirectoryId,
    pub group: Option<Id>,
    #[serde(flatten)]
    pub grade: Grade,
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

    #[test]
    fn student_grade_flattens_its_grade() {
        let graded = StudentGrade {
            account: "etudiant1".parse().unwrap(),
            group: Some("g01".parse().unwrap()),
            grade: Grade::Graded(75.0),
        };
        assert_eq!(
            serde_json::to_value(graded).unwrap(),
            json!({ "account": "etudiant1", "group": "g01", "status": "graded", "grade": 75.0 })
        );
        let absent = StudentGrade {
            account: "etudiant2".parse().unwrap(),
            group: None,
            grade: Grade::Absent,
        };
        assert_eq!(
            serde_json::to_value(absent).unwrap(),
            json!({ "account": "etudiant2", "group": null, "status": "absent" })
        );
    }
}
