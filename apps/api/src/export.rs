//! An activity's grades as a file another system imports (ADR-0044)

use std::{borrow::Cow, iter};

use contracts::{Grade, InvitationStatus, ResultRow};

/// A gradebook format; Moodle's own import is another one
pub(super) trait Export {
    const CONTENT_TYPE: &'static str;
    const EXTENSION: &'static str;

    fn write(grades: &[ResultRow]) -> String;
}

/// One row per person, `provider,subject,name,email,grade,status`, the grade empty unless graded and
/// the subject empty for someone not signed in yet (RFC 4180)
pub(super) struct Csv;

const HEADER: &str = "provider,subject,name,email,grade,status\r\n";

impl Export for Csv {
    const CONTENT_TYPE: &'static str = "text/csv; charset=utf-8";
    const EXTENSION: &'static str = "csv";

    fn write(grades: &[ResultRow]) -> String {
        let rows = grades.iter().map(|row| match row {
            ResultRow::Member(member) => {
                let (grade, status) = match member.grade {
                    Grade::Graded(grade) => (grade.to_string(), "graded"),
                    Grade::Absent => (String::new(), "absent"),
                    Grade::Pending => (String::new(), "pending"),
                    Grade::Ungraded => (String::new(), "ungraded"),
                };
                let person = &member.identity;
                let name = person.name.as_deref().unwrap_or_default();
                let email = person.email.as_ref().map_or("", |email| email.as_str());
                format!(
                    "{},{},{},{},{grade},{status}\r\n",
                    person.provider.as_str(),
                    field(person.subject.as_str()),
                    field(name),
                    field(email),
                )
            }
            ResultRow::Invited(invited) => {
                let status = match invited.status {
                    InvitationStatus::NotJoined => "not-joined",
                    InvitationStatus::Conflict => "conflict",
                };
                format!(
                    "{},,,{},,{status}\r\n",
                    invited.provider.as_str(),
                    field(invited.email.as_str())
                )
            }
        });
        iter::once(HEADER.to_owned()).chain(rows).collect()
    }
}

/// Quoted when it holds a delimiter, a quote or a line break, its quotes doubled
fn field(value: &str) -> Cow<'_, str> {
    if value.contains([',', '"', '\r', '\n']) {
        Cow::Owned(format!("\"{}\"", value.replace('"', "\"\"")))
    } else {
        Cow::Borrowed(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{Identity, Invitation, InvitationStatus, StudentGrade, Subject};

    fn row(subject: &str, name: Option<&str>, grade: Grade) -> ResultRow {
        ResultRow::Member(StudentGrade {
            identity: Identity {
                provider: "ets".parse().unwrap(),
                subject: Subject::Ldap(subject.parse().unwrap()),
                name: name.map(str::to_owned),
                email: None,
            },
            group: None,
            grade,
        })
    }

    #[test]
    fn csv_has_one_row_per_person() {
        let grades = [
            row("alice", Some("Alice"), Grade::Graded(200.0 / 3.0)),
            row("bob", None, Grade::Graded(100.0)),
            row("carol", None, Grade::Absent),
            row("dave", None, Grade::Pending),
            row("erin", None, Grade::Ungraded),
            ResultRow::Invited(Invitation {
                provider: "vhome".parse().unwrap(),
                email: "new@pals.ca".parse().unwrap(),
                status: InvitationStatus::NotJoined,
            }),
        ];
        assert_eq!(
            Csv::write(&grades),
            [
                "provider,subject,name,email,grade,status",
                "ets,alice,Alice,,66.66666666666667,graded",
                "ets,bob,,,100,graded",
                "ets,carol,,,,absent",
                "ets,dave,,,,pending",
                "ets,erin,,,,ungraded",
                "vhome,,,new@pals.ca,,not-joined",
                "",
            ]
            .join("\r\n")
        );
    }

    #[test]
    fn csv_quotes_a_delimiter() {
        assert_eq!(
            Csv::write(&[row("alice", Some("Dion, \"Céline\""), Grade::Absent)]),
            "provider,subject,name,email,grade,status\r\nets,alice,\"Dion, \"\"Céline\"\"\",,,absent\r\n"
        );
    }

    #[test]
    fn empty_csv_keeps_header() {
        assert_eq!(
            Csv::write(&[]),
            "provider,subject,name,email,grade,status\r\n"
        );
    }
}
