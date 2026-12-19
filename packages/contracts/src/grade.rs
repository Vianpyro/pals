//! An activity's grade, out of 100 (ADR-0044)

use serde::Serialize;
use ts_rs::TS;

use crate::{Email, Id, Identity, ProviderSlug};

#[derive(Debug, PartialEq, Serialize, TS)]
#[serde(tag = "status", content = "grade", rename_all = "kebab-case")]
#[ts(export)]
pub enum Grade {
    /// A practice activity has no grading rule, so no final submission (ADR-0044)
    Ungraded,
    /// No final submission at all. The student may be excused, so this is never a 0
    Absent,
    /// A final is still queued, or the judge failed it (ADR-0043)
    Pending,
    /// Out of 100
    Graded(f64),
}

/// A row of an activity's results, as its staff reads it
#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum ResultRow {
    Member(StudentGrade),
    /// Named by a roster through an email and not signed in yet, so no account and no grade (ADR-0057)
    Invited(Invitation),
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct StudentGrade {
    #[serde(flatten)]
    pub identity: Identity,
    pub group: Option<Id>,
    #[serde(flatten)]
    pub grade: Grade,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Invitation {
    pub provider: ProviderSlug,
    #[ts(as = "String")]
    pub email: Email,
    pub status: InvitationStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum InvitationStatus {
    /// Waits for the person's first sign-in
    NotJoined,
    /// Several accounts hold the email, so the roster must name the person by subject
    Conflict,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Subject;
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

    fn celine() -> Identity {
        Identity {
            provider: "dex".parse().unwrap(),
            subject: Subject::Oidc("AbC".parse().unwrap()),
            name: Some("Céline".to_owned()),
            email: Some("celine@pals.ca".parse().unwrap()),
        }
    }

    #[test]
    fn member_row_flattens_identity_and_grade() {
        let graded = ResultRow::Member(StudentGrade {
            identity: celine(),
            group: Some("g01".parse().unwrap()),
            grade: Grade::Graded(75.0),
        });
        assert_eq!(
            serde_json::to_value(graded).unwrap(),
            json!({
                "kind": "member",
                "provider": "dex",
                "subject": "AbC",
                "name": "Céline",
                "email": "celine@pals.ca",
                "group": "g01",
                "status": "graded",
                "grade": 75.0,
            })
        );
    }

    #[test]
    fn invited_row_has_no_grade() {
        let invited = ResultRow::Invited(Invitation {
            provider: "dex".parse().unwrap(),
            email: "celine@pals.ca".parse().unwrap(),
            status: InvitationStatus::Conflict,
        });
        assert_eq!(
            serde_json::to_value(invited).unwrap(),
            json!({ "kind": "invited", "provider": "dex", "email": "celine@pals.ca", "status": "conflict" })
        );
    }
}
