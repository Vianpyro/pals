//! A space's roster, imported from a CSV file when Moodle is not available (ADR-0012, ADR-0057)

use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    fmt,
};

use contracts::{AccountId, Email, Id, LdapSubject, OidcSubject, ProviderSlug, Subject};
use sqlx::{PgConnection, PgPool};

use super::{
    accounts::{self, EmailTrust, IdentityKey},
    providers::Protocol,
};

pub(super) const HEADER: &str = "provider,subject,email,role";

/// What a roster needs to know of a provider identity.toml declares
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Declared {
    pub(super) protocol: Protocol,
    pub(super) emails: EmailTrust,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Designation {
    Subject(Subject),
    Email(Email),
}

/// Someone a roster names at one provider: by their subject, or by an email it vouches for
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Person {
    pub(super) provider: ProviderSlug,
    pub(super) designation: Designation,
}

impl fmt::Display for Person {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let by = match &self.designation {
            Designation::Subject(subject) => subject.as_str(),
            Designation::Email(email) => email.as_str(),
        };
        write!(f, "{}:{by}", self.provider.as_str())
    }
}

/// One role per person: a map cannot list someone twice
pub(super) type Roster = BTreeMap<Person, Id>;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum RosterError {
    Header,
    Line(usize),
    UnknownProvider(usize),
    EmailNotVouched(usize),
    Duplicate(usize),
    Empty,
}

impl fmt::Display for RosterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Header => write!(f, "the first line must be {HEADER:?}"),
            Self::Line(line) => write!(
                f,
                "line {line}: expected a provider, then a subject or an email, then a role of the space"
            ),
            Self::UnknownProvider(line) => {
                write!(f, "line {line}: identity.toml declares no such provider")
            }
            Self::EmailNotVouched(line) => write!(
                f,
                "line {line}: this provider's emails enroll nobody: give the subject"
            ),
            Self::Duplicate(line) => write!(f, "line {line}: this person is already listed"),
            Self::Empty => write!(f, "no enrollment: an empty roster would remove everyone"),
        }
    }
}

impl Error for RosterError {}

pub(super) fn parse(
    csv: &str,
    declared: &HashMap<ProviderSlug, Declared>,
) -> Result<Roster, RosterError> {
    let csv = csv.trim_prefix('\u{feff}');
    let mut lines = csv.lines();
    if lines.next() != Some(HEADER) {
        return Err(RosterError::Header);
    }

    let mut roster = Roster::new();
    for (index, line) in lines.enumerate() {
        let number = index + 2;
        let (person, role) = enrollment(line, declared, number)?;
        if roster.insert(person, role).is_some() {
            return Err(RosterError::Duplicate(number));
        }
    }

    if roster.is_empty() {
        return Err(RosterError::Empty);
    }

    Ok(roster)
}

// No quoting: a subject holding a comma cannot be listed, and none of the providers PALS meets makes one
fn enrollment(
    line: &str,
    declared: &HashMap<ProviderSlug, Declared>,
    number: usize,
) -> Result<(Person, Id), RosterError> {
    let malformed = RosterError::Line(number);
    let [provider, subject, email, role] = line.split(',').collect::<Vec<_>>()[..] else {
        return Err(malformed);
    };
    let provider: ProviderSlug = provider.parse().map_err(|_| RosterError::Line(number))?;
    let role: Id = role.parse().map_err(|_| RosterError::Line(number))?;
    let declared = *declared
        .get(&provider)
        .ok_or(RosterError::UnknownProvider(number))?;
    let designation = match (subject, email) {
        (subject, "") if !subject.is_empty() => {
            Designation::Subject(subject_of(declared.protocol, subject).ok_or(malformed)?)
        }
        ("", email) if !email.is_empty() => {
            if declared.protocol != Protocol::Oidc || declared.emails != EmailTrust::Authoritative {
                return Err(RosterError::EmailNotVouched(number));
            }
            Designation::Email(email.parse().map_err(|_| malformed)?)
        }
        _ => return Err(malformed),
    };
    Ok((
        Person {
            provider,
            designation,
        },
        role,
    ))
}

fn subject_of(protocol: Protocol, text: &str) -> Option<Subject> {
    match protocol {
        Protocol::Ldap => text.parse::<LdapSubject>().ok().map(Subject::Ldap),
        Protocol::Oidc => text.parse::<OidcSubject>().ok().map(Subject::Oidc),
    }
}

/// A person an operator names on the command line, as `<provider>:<subject>`
pub(super) fn designated(
    text: &str,
    declared: &HashMap<ProviderSlug, Declared>,
) -> Result<IdentityKey, String> {
    let (provider, subject) = text
        .split_once(':')
        .ok_or_else(|| format!("{text}: expected <provider>:<subject>"))?;
    let provider: ProviderSlug = provider
        .parse()
        .map_err(|_| format!("{text}: not a provider's slug"))?;
    let protocol = declared
        .get(&provider)
        .ok_or_else(|| format!("{text}: identity.toml declares no such provider"))?
        .protocol;
    let subject = subject_of(protocol, subject).ok_or_else(|| format!("{text}: not a subject"))?;
    Ok(IdentityKey { provider, subject })
}

/// What an import did: the people enrolled now, and the email lines still waiting
#[derive(Debug, Default)]
pub(super) struct Enrolled {
    pub(super) members: usize,
    pub(super) waiting: Vec<Person>,
    // Emails several identities of the provider hold: no one gets the role until the line names a subject
    pub(super) conflicts: Vec<Person>,
}

pub(super) async fn replace(
    pool: &PgPool,
    space: &Id,
    roster: &Roster,
) -> Result<Enrolled, Box<dyn Error>> {
    let mut transaction = pool.begin().await?;

    // Serialises imports of a space; a sign-in resolving into it locks the pending rows instead
    sqlx::query!(
        "SELECT FROM spaces WHERE id = $1::text FOR UPDATE",
        space.as_str()
    )
    .execute(&mut *transaction)
    .await?;

    let known: Vec<String> = sqlx::query_scalar!(
        r#"SELECT name::text AS "name!" FROM roles WHERE space = $1::text"#,
        space.as_str()
    )
    .fetch_all(&mut *transaction)
    .await?;
    if let Some(role) = roster
        .values()
        .find(|role| !known.iter().any(|known| known == role.as_str()))
    {
        return Err(format!("{} has no role {}", space.as_str(), role.as_str()).into());
    }

    // Pending rows first: a sign-in resolving them commits before, and its bindings are read below
    sqlx::query!(
        "DELETE FROM pending_enrollments WHERE space = $1::text",
        space.as_str()
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        "DELETE FROM member_roles WHERE space = $1::text",
        space.as_str()
    )
    .execute(&mut *transaction)
    .await?;

    let mut enrolled = Enrolled::default();
    let mut reached: HashMap<AccountId, &Person> = HashMap::new();
    let mut emails: (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for (person, role) in roster {
        let account = match &person.designation {
            Designation::Subject(subject) => {
                let key = IdentityKey {
                    provider: person.provider.clone(),
                    subject: subject.clone(),
                };
                accounts::find_or_create(&mut transaction, &key).await?
            }
            Designation::Email(email) => {
                emails.0.push(person.provider.as_str());
                emails.1.push(email.as_str());
                match holder(&mut transaction, space, &person.provider, email).await? {
                    Found::One(account) => account,
                    Found::Nobody => {
                        wait(&mut transaction, space, &person.provider, email, role).await?;
                        enrolled.waiting.push(person.clone());
                        continue;
                    }
                    Found::Several => {
                        wait(&mut transaction, space, &person.provider, email, role).await?;
                        enrolled.conflicts.push(person.clone());
                        continue;
                    }
                }
            }
        };
        if let Some(other) = reached.insert(account, person) {
            return Err(format!("{other} and {person} name the same person").into());
        }
        sqlx::query!(
            "INSERT INTO member_roles (space, account, role) VALUES ($1::text, $2, $3::text)",
            space.as_str(),
            account.uuid(),
            role.as_str(),
        )
        .execute(&mut *transaction)
        .await?;
        enrolled.members += 1;
    }

    sqlx::query!(
        r#"
            DELETE FROM email_bindings
            WHERE space = $1::text
                AND (provider::text, email) NOT IN (SELECT * FROM UNNEST($2::text[], $3::text[]))
        "#,
        space.as_str(),
        &emails.0 as &[&str],
        &emails.1 as &[&str],
    )
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok(enrolled)
}

enum Found {
    One(AccountId),
    Nobody,
    Several,
}

// The line's binding if it was resolved before, else the one identity whose verified email it is
async fn holder(
    connection: &mut PgConnection,
    space: &Id,
    provider: &ProviderSlug,
    email: &Email,
) -> sqlx::Result<Found> {
    let bound = sqlx::query_scalar!(
        "SELECT account FROM email_bindings WHERE space = $1::text AND provider = $2 AND email = $3",
        space.as_str(),
        provider.as_str(),
        email.as_str(),
    )
    .fetch_optional(&mut *connection)
    .await?;
    if let Some(account) = bound {
        return Ok(Found::One(account.into()));
    }

    let holders = sqlx::query_scalar!(
        "SELECT account FROM identities WHERE provider = $1 AND email = $2 LIMIT 2",
        provider.as_str(),
        email.as_str(),
    )
    .fetch_all(&mut *connection)
    .await?;
    let [account] = holders[..] else {
        return Ok(if holders.is_empty() {
            Found::Nobody
        } else {
            Found::Several
        });
    };
    sqlx::query!(
        "INSERT INTO email_bindings (space, provider, email, account) VALUES ($1::text, $2, $3, $4)",
        space.as_str(),
        provider.as_str(),
        email.as_str(),
        account,
    )
    .execute(connection)
    .await?;
    Ok(Found::One(account.into()))
}

async fn wait(
    connection: &mut PgConnection,
    space: &Id,
    provider: &ProviderSlug,
    email: &Email,
    role: &Id,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO pending_enrollments (space, provider, email, role) VALUES ($1::text, $2, $3, $4::text)",
        space.as_str(),
        provider.as_str(),
        email.as_str(),
        role.as_str(),
    )
    .execute(connection)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use contracts::AccountId;
    use std::collections::HashMap;

    const DEX: Declared = Declared {
        protocol: Protocol::Oidc,
        emails: EmailTrust::Authoritative,
    };

    fn declared() -> HashMap<ProviderSlug, Declared> {
        let directory = Declared {
            protocol: Protocol::Ldap,
            emails: EmailTrust::Informative,
        };
        let informative = Declared {
            protocol: Protocol::Oidc,
            emails: EmailTrust::Informative,
        };
        [("dev", directory), ("dex", DEX), ("games", informative)]
            .map(|(slug, declared)| (slug.parse().unwrap(), declared))
            .into()
    }

    fn read(csv: &str) -> Result<Roster, RosterError> {
        parse(csv, &declared())
    }

    fn csv(lines: &str) -> String {
        format!("{HEADER}\n{lines}")
    }

    fn subject(provider: &str, subject: Subject) -> Person {
        Person {
            provider: provider.parse().unwrap(),
            designation: Designation::Subject(subject),
        }
    }

    fn email(address: &str) -> Person {
        Person {
            provider: "dex".parse().unwrap(),
            designation: Designation::Email(address.parse().unwrap()),
        }
    }

    #[test]
    fn reads_each_designation() {
        let roster = read(&csv(
            "dev,ETUDIANT1,,student\ndex,AbC,,ta\ndex,,Celine@PALS.ca,student\n",
        ));

        let expected: Roster = [
            (
                subject("dev", Subject::Ldap("etudiant1".parse().unwrap())),
                "student",
            ),
            (subject("dex", Subject::Oidc("AbC".parse().unwrap())), "ta"),
            (email("celine@pals.ca"), "student"),
        ]
        .map(|(person, role)| (person, role.parse().unwrap()))
        .into();
        assert_eq!(roster, Ok(expected));
    }

    #[test]
    fn reads_a_file_saved_by_excel() {
        let roster = read(&format!("\u{feff}{HEADER}\r\ndev,etudiant1,,ta\r\n"));

        assert_eq!(roster.map(|roster| roster.len()), Ok(1));
    }

    #[test]
    fn refuses_another_header() {
        assert_eq!(
            read("account,role\netudiant1,student\n"),
            Err(RosterError::Header)
        );
        assert_eq!(read(""), Err(RosterError::Header));
    }

    #[test]
    fn refuses_and_names_bad_line() {
        let lines = [
            "dev,etudiant1,student",
            "dev,etudiant1,,Student",
            "dev,,,student",
            "dev,etudiant1,e@pals.ca,student",
            "dex,,not-an-email,student",
            " dev,etudiant1,,student",
            "dev,etudiant1,,student,ta",
            "",
        ];
        for line in lines {
            let roster = read(&csv(&format!("dev,etudiant2,,student\n{line}\n")));

            assert_eq!(roster, Err(RosterError::Line(3)), "{line:?}");
        }
    }

    #[test]
    fn refuses_unknown_provider() {
        let roster = read(&csv("nowhere,etudiant1,,student\n"));

        assert_eq!(roster, Err(RosterError::UnknownProvider(2)));
    }

    #[test]
    fn email_needs_vouching_provider() {
        for provider in ["dev", "games"] {
            let roster = read(&csv(&format!("{provider},,e@pals.ca,student\n")));

            assert_eq!(roster, Err(RosterError::EmailNotVouched(2)), "{provider}");
        }
    }

    #[test]
    fn refuses_a_person_listed_twice() {
        for again in ["dev,ETUDIANT1,,ta", "dex,,C@pals.ca,ta"] {
            let roster = read(&csv(&format!(
                "dev,etudiant1,,student\ndex,,c@pals.ca,student\n{again}\n"
            )));

            assert_eq!(roster, Err(RosterError::Duplicate(4)), "{again}");
        }
    }

    #[test]
    fn refuses_an_empty_roster() {
        assert_eq!(read(&csv("")), Err(RosterError::Empty));
    }

    #[test]
    fn tells_the_operator_what_to_fix() {
        let messages = [
            RosterError::Header,
            RosterError::Line(4),
            RosterError::UnknownProvider(5),
            RosterError::EmailNotVouched(6),
            RosterError::Duplicate(7),
            RosterError::Empty,
        ]
        .map(|error| error.to_string());

        assert_eq!(
            messages,
            [
                r#"the first line must be "provider,subject,email,role""#,
                "line 4: expected a provider, then a subject or an email, then a role of the space",
                "line 5: identity.toml declares no such provider",
                "line 6: this provider's emails enroll nobody: give the subject",
                "line 7: this person is already listed",
                "no enrollment: an empty roster would remove everyone",
            ]
        );
    }

    #[test]
    fn owner_reads_provider_and_subject() {
        let owner = designated("dex:sub:with:colons", &declared()).unwrap();
        assert_eq!(
            owner.subject,
            Subject::Oidc("sub:with:colons".parse().unwrap())
        );
        let owner = designated("dev:ENSEIGNANT1", &declared()).unwrap();
        assert_eq!(owner.subject, Subject::Ldap("enseignant1".parse().unwrap()));
        for wrong in ["enseignant1", "nowhere:enseignant1", "dev:"] {
            assert!(designated(wrong, &declared()).is_err(), "{wrong}");
        }
    }

    async fn subjects(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT subject FROM identities ORDER BY subject")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    async fn dex(pool: &PgPool) {
        sqlx::query("INSERT INTO identity_providers VALUES ('dex', 'oidc', 'https://dex.invalid')")
            .execute(pool)
            .await
            .unwrap();
    }

    // A person who signed in at Dex with a verified email
    async fn signed_in(pool: &PgPool, sub: &str, address: &str) -> AccountId {
        let account = accounts::find_or_create(
            &mut pool.acquire().await.unwrap(),
            &IdentityKey {
                provider: "dex".parse().unwrap(),
                subject: Subject::Oidc(sub.parse().unwrap()),
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE identities SET email = $1 WHERE subject = $2")
            .bind(address)
            .bind(sub)
            .execute(pool)
            .await
            .unwrap();
        account
    }

    async fn enroll(pool: &PgPool, lines: &str) -> Enrolled {
        replace(
            pool,
            &"log200".parse().unwrap(),
            &read(&csv(lines)).unwrap(),
        )
        .await
        .unwrap()
    }

    async fn role(pool: &PgPool, account: AccountId) -> Option<String> {
        sqlx::query_scalar(
            "SELECT role::text FROM member_roles WHERE space = 'log200' AND account = $1",
        )
        .bind(account.uuid())
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    async fn count(pool: &PgPool, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn replace_leaves_exactly_the_roster(pool: PgPool) {
        fixtures::provider(&pool).await;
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

        // A second import of the same roster changes nothing
        for _ in 0..2 {
            let enrolled = enroll(&pool, "dev,etudiant1,,ta\ndev,ETUDIANT2,,student\n").await;
            assert_eq!(enrolled.members, 2);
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
    async fn unknown_email_waits(pool: PgPool) {
        dex(&pool).await;
        let enrolled = enroll(&pool, "dex,,celine@pals.ca,student\n").await;

        assert_eq!(enrolled.members, 0);
        assert_eq!(enrolled.waiting, [email("celine@pals.ca")]);
        assert_eq!(count(&pool, "pending_enrollments").await, 1);
        assert!(subjects(&pool).await.is_empty());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn known_email_binds_now(pool: PgPool) {
        dex(&pool).await;
        let celine = signed_in(&pool, "celine", "celine@pals.ca").await;

        let enrolled = enroll(&pool, "dex,,celine@pals.ca,student\n").await;

        assert_eq!(enrolled.members, 1);
        assert_eq!(role(&pool, celine).await.as_deref(), Some("student"));
        assert_eq!(count(&pool, "email_bindings").await, 1);
        assert_eq!(count(&pool, "pending_enrollments").await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn binding_survives_email_change(pool: PgPool) {
        dex(&pool).await;
        let celine = signed_in(&pool, "celine", "celine@pals.ca").await;
        enroll(&pool, "dex,,celine@pals.ca,student\n").await;
        signed_in(&pool, "celine", "dion@pals.ca").await;

        let enrolled = enroll(&pool, "dex,,celine@pals.ca,ta\n").await;

        assert_eq!(enrolled.members, 1);
        assert_eq!(role(&pool, celine).await.as_deref(), Some("ta"));
        assert_eq!(count(&pool, "pending_enrollments").await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn dropped_line_clears_email(pool: PgPool) {
        fixtures::provider(&pool).await;
        dex(&pool).await;
        let celine = signed_in(&pool, "celine", "celine@pals.ca").await;
        enroll(
            &pool,
            "dex,,celine@pals.ca,student\ndex,,other@pals.ca,student\n",
        )
        .await;

        enroll(&pool, "dev,etudiant1,,student\n").await;

        assert_eq!(role(&pool, celine).await, None);
        assert_eq!(count(&pool, "email_bindings").await, 0);
        assert_eq!(count(&pool, "pending_enrollments").await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn shared_email_is_conflict(pool: PgPool) {
        dex(&pool).await;
        signed_in(&pool, "former", "celine@pals.ca").await;
        signed_in(&pool, "celine", "celine@pals.ca").await;

        let enrolled = enroll(&pool, "dex,,celine@pals.ca,student\n").await;

        assert_eq!(enrolled.members, 0);
        assert_eq!(enrolled.conflicts, [email("celine@pals.ca")]);
        assert_eq!(count(&pool, "pending_enrollments").await, 1);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn same_person_twice_refused(pool: PgPool) {
        dex(&pool).await;
        signed_in(&pool, "celine", "celine@pals.ca").await;
        let space = "log200".parse().unwrap();
        let roster = read(&csv("dex,celine,,student\ndex,,celine@pals.ca,ta\n")).unwrap();

        let error = replace(&pool, &space, &roster).await.unwrap_err();

        assert_eq!(
            error.to_string(),
            "dex:celine and dex:celine@pals.ca name the same person"
        );
        assert_eq!(count(&pool, "member_roles").await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn failed_import_leaves_no_account(pool: PgPool) {
        fixtures::provider(&pool).await;
        let unknown: Id = "log999".parse().unwrap();
        let roster = read(&csv("dev,etudiant1,,student\n")).unwrap();

        replace(&pool, &unknown, &roster).await.unwrap_err();

        assert!(subjects(&pool).await.is_empty());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_role_names_itself(pool: PgPool) {
        fixtures::provider(&pool).await;
        let space: Id = "log200".parse().unwrap();
        let roster = read(&csv("dev,etudiant1,,student\ndev,etudiant2,,auditor\n")).unwrap();

        let error = replace(&pool, &space, &roster).await.unwrap_err();

        assert_eq!(error.to_string(), "log200 has no role auditor");
        assert!(subjects(&pool).await.is_empty());
    }
}
