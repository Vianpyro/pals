//! An offering's roster, imported from a CSV file when Moodle is not available (ADR-0012)

use std::{collections::BTreeMap, error::Error, fmt};

use contracts::{DirectoryId, Id};
use sqlx::PgPool;

use super::accounts;

const HEADER: &str = "account,role";

/// One role per person: a map cannot list someone twice
pub(super) type Roster = BTreeMap<DirectoryId, OfferingRole>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "offering_role", rename_all = "lowercase")]
pub(super) enum OfferingRole {
    Student,
    Ta,
    Instructor,
    Coordinator,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum RosterError {
    Header,
    Line(usize),
    Duplicate(usize),
    Empty,
}

impl fmt::Display for RosterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Header => write!(f, "the first line must be {HEADER:?}"),
            Self::Line(line) => write!(
                f,
                "line {line}: expected an account, then student, ta, instructor or coordinator"
            ),
            Self::Duplicate(line) => write!(f, "line {line}: this account is already listed"),
            Self::Empty => write!(f, "no enrollment: an empty roster would remove everyone"),
        }
    }
}

impl Error for RosterError {}

pub(super) fn parse(csv: &str) -> Result<Roster, RosterError> {
    let csv = csv.trim_prefix('\u{feff}');
    let mut lines = csv.lines();
    if lines.next() != Some(HEADER) {
        return Err(RosterError::Header);
    }

    let mut roster = Roster::new();
    for (index, line) in lines.enumerate() {
        let number = index + 2;
        let (account, role) = enrollment(line).ok_or(RosterError::Line(number))?;
        if roster.insert(account, role).is_some() {
            return Err(RosterError::Duplicate(number));
        }
    }

    if roster.is_empty() {
        return Err(RosterError::Empty);
    }

    Ok(roster)
}

fn enrollment(line: &str) -> Option<(DirectoryId, OfferingRole)> {
    let (account, role) = line.split_once(',')?;
    let role = match role {
        "student" => OfferingRole::Student,
        "ta" => OfferingRole::Ta,
        "instructor" => OfferingRole::Instructor,
        "coordinator" => OfferingRole::Coordinator,
        _ => return None,
    };
    Some((account.parse().ok()?, role))
}

pub(super) async fn replace(pool: &PgPool, offering: &Id, roster: &Roster) -> sqlx::Result<()> {
    let mut transaction = pool.begin().await?;

    sqlx::query!(
        "DELETE FROM offering_roles WHERE offering = $1::text",
        offering.as_str()
    )
    .execute(&mut *transaction)
    .await?;

    for (person, role) in roster {
        let account = accounts::find_or_create(&mut transaction, person).await?;
        sqlx::query!(
            "INSERT INTO offering_roles (offering, account, role) VALUES ($1::text, $2, $3)",
            offering.as_str(),
            account.uuid(),
            *role as OfferingRole,
        )
        .execute(&mut *transaction)
        .await?;
    }

    transaction.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn enrolled<const N: usize>(people: [(&str, OfferingRole); N]) -> Roster {
        people
            .map(|(account, role)| (account.parse().unwrap(), role))
            .into()
    }

    async fn subjects(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT subject FROM identities ORDER BY subject")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[test]
    fn reads_each_enrollment() {
        let roster = parse("account,role\netudiant1,student\nenseignant1,instructor\n");

        assert_eq!(
            roster,
            Ok(enrolled([
                ("etudiant1", OfferingRole::Student),
                ("enseignant1", OfferingRole::Instructor),
            ]))
        );
    }

    #[test]
    fn reads_a_file_saved_by_excel() {
        let roster = parse("\u{feff}account,role\r\netudiant1,ta\r\n");

        assert_eq!(roster, Ok(enrolled([("etudiant1", OfferingRole::Ta)])));
    }

    #[test]
    fn refuses_another_header() {
        assert_eq!(
            parse("user,role\netudiant1,student\n"),
            Err(RosterError::Header)
        );
        assert_eq!(parse(""), Err(RosterError::Header));
    }

    #[test]
    fn refuses_and_names_bad_line() {
        let lines = [
            "etudiant1",
            "etudiant1,admin",
            ",student",
            " etudiant1,student",
            "etudiant1,student,ta",
            "",
        ];
        for line in lines {
            let csv = format!("account,role\netudiant2,student\n{line}\n");

            assert_eq!(parse(&csv), Err(RosterError::Line(3)), "{line:?}");
        }
    }

    #[test]
    fn refuses_an_account_listed_twice() {
        for again in ["etudiant1", "ETUDIANT1"] {
            let csv = format!("account,role\netudiant1,student\n{again},ta\n");

            assert_eq!(parse(&csv), Err(RosterError::Duplicate(3)), "{again}");
        }
    }

    #[test]
    fn refuses_an_empty_roster() {
        assert_eq!(parse("account,role\n"), Err(RosterError::Empty));
    }

    #[test]
    fn tells_the_operator_what_to_fix() {
        let messages = [
            RosterError::Header,
            RosterError::Line(4),
            RosterError::Duplicate(5),
            RosterError::Empty,
        ]
        .map(|error| error.to_string());

        assert_eq!(
            messages,
            [
                r#"the first line must be "account,role""#,
                "line 4: expected an account, then student, ta, instructor or coordinator",
                "line 5: this account is already listed",
                "no enrollment: an empty roster would remove everyone",
            ]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("offerings"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn replace_leaves_exactly_the_roster(pool: PgPool) {
        for (offering, student) in [
            ("log200", "parti"),
            ("log200", "etudiant1"),
            ("log121", "parti"),
        ] {
            sqlx::query("INSERT INTO offering_roles VALUES ($1, $2, 'student')")
                .bind(offering)
                .bind(fixtures::account(&pool, student).await.uuid())
                .execute(&pool)
                .await
                .unwrap();
        }
        let offering: Id = "log200".parse().unwrap();
        let roster = parse("account,role\netudiant1,ta\nETUDIANT2,student\n").unwrap();

        // A second import of the same roster changes nothing
        for _ in 0..2 {
            replace(&pool, &offering, &roster).await.unwrap();
        }

        let rows: Vec<(String, String, String)> = sqlx::query_as(
            r#"
                SELECT offering::text, subject, role::text
                FROM offering_roles JOIN identities USING (account)
                ORDER BY offering, subject
            "#,
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let expected = [
            ("log121", "parti", "student"),
            ("log200", "etudiant1", "ta"),
            ("log200", "etudiant2", "student"),
        ]
        .map(|(offering, subject, role)| {
            (offering.to_owned(), subject.to_owned(), role.to_owned())
        });
        assert_eq!(rows, expected);
        assert_eq!(subjects(&pool).await, ["etudiant1", "etudiant2", "parti"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("offerings"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn failed_import_leaves_no_account(pool: PgPool) {
        let unknown: Id = "log999".parse().unwrap();
        let roster = parse("account,role\netudiant1,student\n").unwrap();

        replace(&pool, &unknown, &roster).await.unwrap_err();

        assert!(subjects(&pool).await.is_empty());
    }
}
