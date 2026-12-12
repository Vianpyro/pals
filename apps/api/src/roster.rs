//! A space's roster, imported from a CSV file when Moodle is not available (ADR-0012)

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use contracts::{Id, LdapSubject, ProviderSlug, Subject};
use sqlx::PgPool;

use super::accounts::{self, IdentityKey};

const HEADER: &str = "account,role";

/// One role per person: a map cannot list someone twice
pub(super) type Roster = BTreeMap<LdapSubject, Id>;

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
                "line {line}: expected an account, then a role of the space"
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

fn enrollment(line: &str) -> Option<(LdapSubject, Id)> {
    let (account, role) = line.split_once(',')?;
    Some((account.parse().ok()?, role.parse().ok()?))
}

pub(super) async fn replace(
    pool: &PgPool,
    provider: &ProviderSlug,
    space: &Id,
    roster: &Roster,
) -> sqlx::Result<(), Box<dyn Error>> {
    let mut transaction = pool.begin().await?;

    let known: BTreeSet<String> = sqlx::query_scalar!(
        r#"SELECT name::text AS "name!" FROM roles WHERE space = $1::text"#,
        space.as_str()
    )
    .fetch_all(&mut *transaction)
    .await?
    .into_iter()
    .collect();

    if let Some(role) = roster.values().find(|role| !known.contains(role.as_str())) {
        return Err(format!("{} has no role {}", space.as_str(), role.as_str()).into());
    }

    sqlx::query!(
        "DELETE FROM member_roles WHERE space = $1::text",
        space.as_str()
    )
    .execute(&mut *transaction)
    .await?;

    for (person, role) in roster {
        let key = IdentityKey {
            provider: provider.clone(),
            subject: Subject::Ldap(person.clone()),
        };
        let account = accounts::find_or_create(&mut transaction, &key).await?;
        sqlx::query!(
            "INSERT INTO member_roles (space, account, role) VALUES ($1::text, $2, $3::text)",
            space.as_str(),
            account.uuid(),
            role.as_str(),
        )
        .execute(&mut *transaction)
        .await?;
    }

    transaction.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn enrolled<const N: usize>(people: [(&str, &str); N]) -> Roster {
        people
            .map(|(account, role)| (account.parse().unwrap(), role.parse().unwrap()))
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
                ("etudiant1", "student"),
                ("enseignant1", "instructor"),
            ]))
        );
    }

    #[test]
    fn reads_a_file_saved_by_excel() {
        let roster = parse("\u{feff}account,role\r\netudiant1,ta\r\n");

        assert_eq!(roster, Ok(enrolled([("etudiant1", "ta")])));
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
            "etudiant1,Student",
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
                "line 4: expected an account, then a role of the space",
                "line 5: this account is already listed",
                "no enrollment: an empty roster would remove everyone",
            ]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn replace_leaves_exactly_the_roster(pool: PgPool) {
        for (space, student) in [
            ("log200", "parti"),
            ("log200", "etudiant1"),
            ("log121", "parti"),
        ] {
            sqlx::query("INSERT INTO member_roles VALUES ($1, $2, 'student')")
                .bind(space)
                .bind(fixtures::account(&pool, student).await.uuid())
                .execute(&pool)
                .await
                .unwrap();
        }
        let space: Id = "log200".parse().unwrap();
        let roster = parse("account,role\netudiant1,ta\nETUDIANT2,student\n").unwrap();

        // A second import of the same roster changes nothing
        for _ in 0..2 {
            replace(&pool, &fixtures::provider(&pool).await, &space, &roster)
                .await
                .unwrap();
        }

        let rows: Vec<(String, String, String)> = sqlx::query_as(
            r#"
                SELECT space::text, subject, role::text
                FROM member_roles JOIN identities USING (account)
                ORDER BY space, subject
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
        .map(|(space, subject, role)| (space.to_owned(), subject.to_owned(), role.to_owned()));
        assert_eq!(rows, expected);
        assert_eq!(subjects(&pool).await, ["etudiant1", "etudiant2", "parti"]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn failed_import_leaves_no_account(pool: PgPool) {
        let unknown: Id = "log999".parse().unwrap();
        let roster = parse("account,role\netudiant1,student\n").unwrap();

        replace(&pool, &fixtures::provider(&pool).await, &unknown, &roster)
            .await
            .unwrap_err();

        assert!(subjects(&pool).await.is_empty());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_role_names_itself(pool: PgPool) {
        let space: Id = "log200".parse().unwrap();
        let roster = parse("account,role\netudiant1,student\netudiant2,auditor\n").unwrap();

        let error = replace(&pool, &fixtures::provider(&pool).await, &space, &roster)
            .await
            .unwrap_err();

        assert_eq!(error.to_string(), "log200 has no role auditor");
        assert!(subjects(&pool).await.is_empty());
    }
}
