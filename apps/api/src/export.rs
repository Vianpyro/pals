//! An activity's grades as a file another system imports (ADR-0044)

use std::{borrow::Cow, iter};

use contracts::{Grade, StudentGrade};

/// A gradebook format; Moodle's own import is another one
pub(super) trait Export {
    const CONTENT_TYPE: &'static str;
    const EXTENSION: &'static str;

    fn write(grades: &[StudentGrade]) -> String;
}

/// One row per student, `account,grade,status`, the grade empty unless graded (RFC 4180)
pub(super) struct Csv;

impl Export for Csv {
    const CONTENT_TYPE: &'static str = "text/csv; charset=utf-8";
    const EXTENSION: &'static str = "csv";

    fn write(grades: &[StudentGrade]) -> String {
        let rows = grades.iter().map(|row| {
            let (grade, status) = match row.grade {
                Grade::Graded(grade) => (grade.to_string(), "graded"),
                Grade::Absent => (String::new(), "absent"),
                Grade::Pending => (String::new(), "pending"),
                Grade::Ungraded => (String::new(), "ungraded"),
            };
            format!("{},{grade},{status}\r\n", field(row.account.as_str()))
        });
        iter::once("account,grade,status\r\n".to_owned())
            .chain(rows)
            .collect()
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

    fn row(account: &str, group: Option<&str>, grade: Grade) -> StudentGrade {
        StudentGrade {
            account: account.parse().unwrap(),
            group: group.map(|group| group.parse().unwrap()),
            grade,
        }
    }

    #[test]
    fn csv_has_one_row_per_student() {
        let grades = [
            row("alice", Some("g01"), Grade::Graded(200.0 / 3.0)),
            row("bob", Some("g01"), Grade::Graded(100.0)),
            row("carol", None, Grade::Absent),
            row("dave", None, Grade::Pending),
            row("erin", None, Grade::Ungraded),
        ];
        assert_eq!(
            Csv::write(&grades),
            [
                "account,grade,status",
                "alice,66.66666666666667,graded",
                "bob,100,graded",
                "carol,,absent",
                "dave,,pending",
                "erin,,ungraded",
                "",
            ]
            .join("\r\n")
        );
    }

    #[test]
    fn csv_quotes_a_delimiter() {
        assert_eq!(
            Csv::write(&[row("a,b\"c", None, Grade::Absent)]),
            "account,grade,status\r\n\"a,b\"\"c\",,absent\r\n"
        );
    }

    #[test]
    fn empty_csv_keeps_header() {
        assert_eq!(Csv::write(&[]), "account,grade,status\r\n");
    }
}
