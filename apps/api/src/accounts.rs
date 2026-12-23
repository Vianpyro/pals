//! The account behind each identity, created the first time the platform meets it (ADR-0049, ADR-0057)

use std::{error::Error, fmt};

use contracts::{AccountId, Email, Id, Identity, ProviderSlug, Subject};
use serde::Deserialize;
use sqlx::{Connection, PgConnection};

use super::providers::Protocol;

/// Whether a person the provider vouches for gets an account without being enrolled first
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum AccountPolicy {
    Open,
    Enrolled,
}

/// Whether the host trusts a provider's verified email enough to enroll by it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum EmailTrust {
    Authoritative,
    Informative,
}

/// How a provider admits the people it vouches for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Admission {
    pub(super) accounts: AccountPolicy,
    pub(super) emails: EmailTrust,
}

/// One person at one provider, the provider's subject under the slug the host gave it
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IdentityKey {
    pub(super) provider: ProviderSlug,
    pub(super) subject: Subject,
}

/// What the provider says about the person, nothing it does not vouch for
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Profile {
    pub(super) name: Option<String>,
    pub(super) email: Option<Email>,
}

/// What every adapter hands over once the provider has vouched for the person
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct VerifiedIdentity {
    pub(super) key: IdentityKey,
    pub(super) profile: Profile,
}

impl From<VerifiedIdentity> for Identity {
    fn from(identity: VerifiedIdentity) -> Self {
        Self {
            provider: identity.key.provider,
            subject: identity.key.subject,
            name: identity.profile.name,
            email: identity.profile.email,
        }
    }
}

/// Why a person the provider vouched for opens no session
#[derive(Debug)]
pub(super) enum Refusal {
    NotEnrolled,
    Database(sqlx::Error),
}

impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotEnrolled => write!(f, "not enrolled, and the provider opens no account"),
            Self::Database(error) => write!(f, "{error}"),
        }
    }
}

impl Error for Refusal {}

/// The account of a person the provider has just vouched for
pub(super) async fn sign_in(
    connection: &mut PgConnection,
    identity: &VerifiedIdentity,
    admission: Admission,
) -> Result<AccountId, Refusal> {
    let mut transaction = connection.begin().await?;
    let vouched = match admission.emails {
        EmailTrust::Authoritative => identity.profile.email.as_ref(),
        EmailTrust::Informative => None,
    };
    let provider = &identity.key.provider;
    let account = match refresh(&mut transaction, identity).await? {
        Some(account) => account,
        None => {
            let awaited = match vouched {
                Some(email) => awaited(&mut transaction, provider, email).await?,
                None => false,
            };
            if admission.accounts == AccountPolicy::Enrolled && !awaited {
                return Err(Refusal::NotEnrolled);
            }
            create(&mut transaction, identity).await?
        }
    };
    if let Some(email) = vouched {
        resolve(&mut transaction, provider, email, account).await?;
    }
    transaction.commit().await?;
    Ok(account)
}

async fn refresh(
    connection: &mut PgConnection,
    identity: &VerifiedIdentity,
) -> sqlx::Result<Option<AccountId>> {
    let IdentityKey { provider, subject } = &identity.key;
    let account = sqlx::query_scalar!(
        "UPDATE identities SET name = $3, email = $4 WHERE provider = $1 AND subject = $2 RETURNING account",
        provider.as_str(),
        subject.as_str(),
        identity.profile.name,
        identity.profile.email.as_ref().map(Email::as_str),
    )
    .fetch_optional(connection)
    .await?;
    Ok(account.map(AccountId::from))
}

// An email another identity of the provider holds proves nothing, so it waits for the operator
async fn awaited(
    connection: &mut PgConnection,
    provider: &ProviderSlug,
    email: &Email,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
            SELECT EXISTS (SELECT FROM pending_enrollments WHERE provider = $1 AND email = $2)
                AND NOT EXISTS (SELECT FROM identities WHERE provider = $1 AND email = $2)
                AS "awaited!"
        "#,
        provider.as_str(),
        email.as_str(),
    )
    .fetch_one(connection)
    .await
}

async fn resolve(
    connection: &mut PgConnection,
    provider: &ProviderSlug,
    email: &Email,
    account: AccountId,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
            WITH resolved AS (
                DELETE FROM pending_enrollments
                WHERE provider = $1 AND email = $2
                    AND NOT EXISTS (
                        SELECT FROM identities WHERE provider = $1 AND email = $2 AND account <> $3
                    )
                RETURNING space, role
            ), bound AS (
                INSERT INTO email_bindings (space, provider, email, account)
                SELECT space, $1, $2, $3 FROM resolved
                ON CONFLICT DO NOTHING
            )
            INSERT INTO member_roles (space, account, role)
            SELECT space, $3, role FROM resolved
            ON CONFLICT DO NOTHING
        "#,
        provider.as_str(),
        email.as_str(),
        account.uuid(),
    )
    .execute(connection)
    .await?;
    Ok(())
}

async fn create(
    connection: &mut PgConnection,
    identity: &VerifiedIdentity,
) -> sqlx::Result<AccountId> {
    let IdentityKey { provider, subject } = &identity.key;
    // An operator may designate the same person meanwhile, and then the account insert does nothing
    let account = sqlx::query_scalar!(
        r#"
            WITH linked AS (
                INSERT INTO identities (provider, protocol, subject, account, name, email)
                VALUES ($1, $2, $3, uuidv7(), $4, $5)
                ON CONFLICT (provider, subject) DO UPDATE SET name = excluded.name, email = excluded.email
                RETURNING account
            ), opened AS (
                INSERT INTO accounts (id) SELECT account FROM linked ON CONFLICT DO NOTHING
            )
            SELECT account AS "account!" FROM linked
        "#,
        provider.as_str(),
        Protocol::from(subject) as Protocol,
        subject.as_str(),
        identity.profile.name,
        identity.profile.email.as_ref().map(Email::as_str),
    )
    .fetch_one(connection)
    .await?;
    Ok(account.into())
}

/// The account of a person designated by an operator, before any sign-in
pub(super) async fn find_or_create(
    connection: &mut PgConnection,
    key: &IdentityKey,
) -> sqlx::Result<AccountId> {
    let created = sqlx::query_scalar!(
        r#"
            WITH linked AS (
                INSERT INTO identities (provider, protocol, subject, account)
                VALUES ($1, $2, $3, uuidv7())
                ON CONFLICT (provider, subject) DO NOTHING
                RETURNING account
            )
            INSERT INTO accounts (id) SELECT account FROM linked
            RETURNING id
        "#,
        key.provider.as_str(),
        Protocol::from(&key.subject) as Protocol,
        key.subject.as_str()
    )
    .fetch_optional(&mut *connection)
    .await?;

    let account = match created {
        Some(account) => account,
        None => {
            sqlx::query_scalar!(
                "SELECT account FROM identities WHERE provider = $1 AND subject = $2",
                key.provider.as_str(),
                key.subject.as_str()
            )
            .fetch_one(connection)
            .await?
        }
    };
    Ok(account.into())
}

/// What erasing a person's account did, or why it did not
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Erasure {
    Unknown,
    /// The spaces where the account still holds a role or that it owns
    Holds(Vec<Id>),
    Erased(Erased),
}

/// The erased account and how many of its rows went with it, holding nothing that names the person
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Erased {
    pub(super) account: AccountId,
    pub(super) identities: i64,
    pub(super) sessions: i64,
    pub(super) drafts: i64,
    pub(super) runs: i64,
}

/// Deletes an account and everything it owns, unless a space still counts on it (Law 25 erasure)
pub(super) async fn erase(
    connection: &mut PgConnection,
    key: &IdentityKey,
) -> Result<Erasure, sqlx::Error> {
    let mut transaction = connection.begin().await?;
    // Locked, so a role granted meanwhile waits, then fails on the deleted account
    let Some(account) = sqlx::query_scalar!(
        r#"
            SELECT accounts.id FROM identities JOIN accounts ON accounts.id = identities.account
            WHERE provider = $1 AND subject = $2
            FOR UPDATE OF accounts
        "#,
        key.provider.as_str(),
        key.subject.as_str()
    )
    .fetch_optional(&mut *transaction)
    .await?
    else {
        return Ok(Erasure::Unknown);
    };

    let held = sqlx::query_scalar!(
        r#"
            SELECT space AS "space!" FROM member_roles WHERE account = $1
            UNION SELECT id FROM spaces WHERE owner = $1
            ORDER BY 1
        "#,
        account
    )
    .fetch_all(&mut *transaction)
    .await?;
    if !held.is_empty() {
        let spaces = held
            .into_iter()
            .map(Id::try_from)
            .collect::<Result<_, _>>()
            .map_err(|error| sqlx::Error::Decode(error.into()))?;
        return Ok(Erasure::Holds(spaces));
    }

    let counted = sqlx::query!(
        r#"
            SELECT
                (SELECT count(*) FROM identities WHERE account = $1) AS "identities!",
                (SELECT count(*) FROM sessions JOIN identities USING (provider, subject) WHERE account = $1) AS "sessions!",
                (SELECT count(*) FROM drafts WHERE author = $1) AS "drafts!",
                (SELECT count(*) FROM jobs WHERE author = $1) AS "runs!"
        "#,
        account
    )
    .fetch_one(&mut *transaction)
    .await?;
    sqlx::query!("DELETE FROM accounts WHERE id = $1", account)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;

    Ok(Erasure::Erased(Erased {
        account: account.into(),
        identities: counted.identities,
        sessions: counted.sessions,
        drafts: counted.drafts,
        runs: counted.runs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{account, key, provider};
    use sqlx::PgPool;
    use std::time::Duration;

    async fn accounts(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM accounts")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn profile(pool: &PgPool, subject: &str) -> (Option<String>, Option<String>) {
        sqlx::query_as("SELECT name, email FROM identities WHERE subject = $1")
            .bind(subject)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    fn verified(key: IdentityKey, name: Option<&str>, email: Option<&str>) -> VerifiedIdentity {
        VerifiedIdentity {
            key,
            profile: Profile {
                name: name.map(str::to_owned),
                email: email.map(|email| email.parse().unwrap()),
            },
        }
    }

    async fn blocked(pool: &PgPool) {
        for _ in 0..100 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("nothing waits for the first sign-in");
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn person_keeps_one_account(pool: PgPool) {
        let first = account(&pool, "etudiant1").await;
        assert_eq!(account(&pool, "ETUDIANT1").await, first);
        assert_eq!(accounts(&pool).await, 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn people_share_no_account(pool: PgPool) {
        let first = account(&pool, "etudiant1").await;
        assert_ne!(account(&pool, "etudiant2").await, first);
        assert_eq!(accounts(&pool).await, 2);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn race_creates_one_account(pool: PgPool) {
        provider(&pool).await;
        let mut transaction = pool.begin().await.unwrap();
        let first = find_or_create(&mut transaction, &key("etudiant1"))
            .await
            .unwrap();
        let (second, ()) = tokio::join!(account(&pool, "etudiant1"), async {
            blocked(&pool).await;
            transaction.commit().await.unwrap();
        });
        assert_eq!(second, first);
        assert_eq!(accounts(&pool).await, 1);
    }

    // Tests connect as a superuser, so this one signs in with the API's privileges
    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn api_role_finds_and_creates(pool: PgPool) {
        provider(&pool).await;
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE api")
            .execute(&mut *transaction)
            .await
            .unwrap();
        let created = find_or_create(&mut transaction, &key("etudiant1"))
            .await
            .unwrap();
        let found = find_or_create(&mut transaction, &key("etudiant1"))
            .await
            .unwrap();
        assert_eq!(found, created);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn api_role_signs_in_again(pool: PgPool) {
        provider(&pool).await;
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE api")
            .execute(&mut *transaction)
            .await
            .unwrap();
        let identity = verified(key("etudiant1"), Some("Céline Dion"), None);
        let created = sign_in(&mut transaction, &identity, OPEN).await.unwrap();
        let again = sign_in(&mut transaction, &identity, OPEN).await.unwrap();
        assert_eq!(again, created);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn sign_in_finds_designated_account(pool: PgPool) {
        let designated = account(&pool, "etudiant1").await;
        let identity = verified(key("etudiant1"), None, None);
        let mut connection = pool.acquire().await.unwrap();
        assert_eq!(
            sign_in(&mut connection, &identity, OPEN).await.unwrap(),
            designated
        );
        assert_eq!(accounts(&pool).await, 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn sign_in_refreshes_profile(pool: PgPool) {
        provider(&pool).await;
        let mut connection = pool.acquire().await.unwrap();
        let first = verified(key("etudiant1"), Some("Céline"), Some("C@pals.ca"));
        sign_in(&mut connection, &first, OPEN).await.unwrap();
        assert_eq!(
            profile(&pool, "etudiant1").await,
            (Some("Céline".into()), Some("c@pals.ca".into()))
        );

        let renamed = verified(key("etudiant1"), Some("Céline Dion"), None);
        sign_in(&mut connection, &renamed, OPEN).await.unwrap();
        assert_eq!(
            profile(&pool, "etudiant1").await,
            (Some("Céline Dion".into()), None)
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn oidc_subjects_keep_case(pool: PgPool) {
        sqlx::query("INSERT INTO identity_providers VALUES ('dex', 'oidc', 'https://dex.invalid')")
            .execute(&pool)
            .await
            .unwrap();
        let oidc = |sub: &str| IdentityKey {
            provider: "dex".parse().unwrap(),
            subject: Subject::Oidc(sub.parse().unwrap()),
        };
        let mut connection = pool.acquire().await.unwrap();
        let upper = sign_in(&mut connection, &verified(oidc("AbC"), None, None), OPEN).await;
        let lower = sign_in(&mut connection, &verified(oidc("abc"), None, None), OPEN).await;
        assert_ne!(upper.unwrap(), lower.unwrap());
    }

    async fn constraint(pool: &PgPool, provider: &str, subject: &str) -> Option<String> {
        let error = sqlx::query(
            r#"
                WITH account AS (INSERT INTO accounts (id) VALUES (uuidv7()) RETURNING id)
                INSERT INTO identities (provider, protocol, subject, account) SELECT $1, 'ldap', $2, id FROM account
            "#,
        )
        .bind(provider)
        .bind(subject)
        .execute(pool)
        .await
        .unwrap_err();
        let error = error.as_database_error().unwrap();
        error.constraint().map(str::to_owned)
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn uppercase_subject_is_refused(pool: PgPool) {
        provider(&pool).await;
        let constraint = constraint(&pool, "dev", "ETUDIANT1").await;
        assert_eq!(constraint.as_deref(), Some("identities_ldap_lowercase"));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_provider_is_refused(pool: PgPool) {
        let constraint = constraint(&pool, "nowhere", "etudiant1").await;
        assert_eq!(
            constraint.as_deref(),
            Some("identities_provider_protocol_fkey")
        );
    }

    const OPEN: Admission = Admission {
        accounts: AccountPolicy::Open,
        emails: EmailTrust::Informative,
    };
    const VOUCHED: Admission = Admission {
        accounts: AccountPolicy::Enrolled,
        emails: EmailTrust::Authoritative,
    };
    const EMAIL: &str = "celine@pals.ca";

    fn dex(sub: &str) -> IdentityKey {
        IdentityKey {
            provider: "dex".parse().unwrap(),
            subject: Subject::Oidc(sub.parse().unwrap()),
        }
    }

    async fn space(pool: &PgPool) {
        let owner = account(pool, "enseignant1").await;
        sqlx::query("INSERT INTO identity_providers VALUES ('dex', 'oidc', 'https://dex.invalid')")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO spaces VALUES ('log200', 'log200', 'a26', 'Structures de données et algorithmes', $1)",
        )
        .bind(owner.uuid())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO roles VALUES ('log200', 'student', 1)")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO pending_enrollments VALUES ('log200', 'dex', $1, 'student')")
            .bind(EMAIL)
            .execute(pool)
            .await
            .unwrap();
    }

    async fn pending(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM pending_enrollments")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn member(pool: &PgPool, account: AccountId) -> Option<String> {
        sqlx::query_scalar(
            "SELECT role::text FROM member_roles WHERE space = 'log200' AND account = $1",
        )
        .bind(account.uuid())
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    async fn bound(pool: &PgPool) -> Option<uuid::Uuid> {
        sqlx::query_scalar("SELECT account FROM email_bindings WHERE email = $1")
            .bind(EMAIL)
            .fetch_optional(pool)
            .await
            .unwrap()
    }

    async fn signed(
        pool: &PgPool,
        key: IdentityKey,
        admission: Admission,
    ) -> Result<AccountId, Refusal> {
        let mut connection = pool.acquire().await.unwrap();
        sign_in(
            &mut connection,
            &verified(key, None, Some(EMAIL)),
            admission,
        )
        .await
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn enrolled_refuses_stranger(pool: PgPool) {
        space(&pool).await;
        let stranger = verified(dex("stranger"), None, Some("other@pals.ca"));
        let mut connection = pool.acquire().await.unwrap();
        let refused = sign_in(&mut connection, &stranger, VOUCHED).await;
        assert!(matches!(refused, Err(Refusal::NotEnrolled)));
        assert_eq!(accounts(&pool).await, 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn enrolled_admits_designated(pool: PgPool) {
        let designated = account(&pool, "etudiant1").await;
        let admission = Admission {
            accounts: AccountPolicy::Enrolled,
            emails: EmailTrust::Informative,
        };
        let mut connection = pool.acquire().await.unwrap();
        let identity = verified(key("etudiant1"), None, None);
        assert_eq!(
            sign_in(&mut connection, &identity, admission)
                .await
                .unwrap(),
            designated
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn vouched_email_resolves(pool: PgPool) {
        space(&pool).await;
        let account = signed(&pool, dex("celine"), VOUCHED).await.unwrap();
        assert_eq!(member(&pool, account).await.as_deref(), Some("student"));
        assert_eq!(bound(&pool).await, Some(account.uuid()));
        assert_eq!(pending(&pool).await, 0);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn known_identity_resolves(pool: PgPool) {
        space(&pool).await;
        sqlx::query("DELETE FROM pending_enrollments")
            .execute(&pool)
            .await
            .unwrap();
        let account = signed(&pool, dex("celine"), OPEN).await.unwrap();
        sqlx::query("INSERT INTO pending_enrollments VALUES ('log200', 'dex', $1, 'student')")
            .bind(EMAIL)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            signed(&pool, dex("celine"), VOUCHED).await.unwrap(),
            account
        );
        assert_eq!(member(&pool, account).await.as_deref(), Some("student"));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn informative_email_waits(pool: PgPool) {
        space(&pool).await;
        let account = signed(&pool, dex("celine"), OPEN).await.unwrap();
        assert_eq!(member(&pool, account).await, None);
        assert_eq!(pending(&pool).await, 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn conflict_stays_pending(pool: PgPool) {
        space(&pool).await;
        let open = Admission {
            accounts: AccountPolicy::Open,
            emails: EmailTrust::Authoritative,
        };
        sqlx::query("DELETE FROM pending_enrollments")
            .execute(&pool)
            .await
            .unwrap();
        signed(&pool, dex("former"), open).await.unwrap();
        sqlx::query("INSERT INTO pending_enrollments VALUES ('log200', 'dex', $1, 'student')")
            .bind(EMAIL)
            .execute(&pool)
            .await
            .unwrap();

        let account = signed(&pool, dex("celine"), open).await.unwrap();
        assert_eq!(member(&pool, account).await, None);
        assert_eq!(pending(&pool).await, 1);
        assert!(matches!(
            signed(&pool, dex("third"), VOUCHED).await,
            Err(Refusal::NotEnrolled)
        ));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn api_role_resolves(pool: PgPool) {
        space(&pool).await;
        let api = crate::fixtures::as_api(&pool).await;
        let account = signed(&api, dex("celine"), VOUCHED).await.unwrap();
        assert_eq!(member(&pool, account).await.as_deref(), Some("student"));
    }

    async fn erased(pool: &PgPool, subject: &str) -> Erasure {
        let mut connection = pool.acquire().await.unwrap();
        erase(&mut connection, &key(subject)).await.unwrap()
    }

    async fn rows(pool: &PgPool, account: AccountId) -> Vec<i64> {
        let mut counts = Vec::new();
        for (table, column) in [
            ("identities", "account"),
            (
                "sessions JOIN identities USING (provider, subject)",
                "account",
            ),
            ("drafts", "author"),
            ("jobs", "author"),
            ("group_members", "account"),
            ("schedules", "account"),
            ("accommodations", "account"),
            ("sittings", "account"),
        ] {
            let query = format!("SELECT count(*) FROM {table} WHERE {column} = $1");
            counts.push(
                sqlx::query_scalar(sqlx::AssertSqlSafe(query))
                    .bind(account.uuid())
                    .fetch_one(pool)
                    .await
                    .unwrap(),
            );
        }
        counts
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn erase_refused_while_member(pool: PgPool) {
        let alice = account(&pool, "alice").await;
        sqlx::query(
            "INSERT INTO member_roles VALUES ('log200', $1, 'student'), ('log121', $1, 'ta')",
        )
        .bind(alice.uuid())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE spaces SET owner = $1 WHERE id = 'log201'")
            .bind(alice.uuid())
            .execute(&pool)
            .await
            .unwrap();

        let held = ["log121", "log200", "log201"].map(|space| space.parse().unwrap());
        assert_eq!(erased(&pool, "alice").await, Erasure::Holds(held.into()));
        assert_eq!(rows(&pool, alice).await[0], 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn erase_unknown(pool: PgPool) {
        provider(&pool).await;
        assert_eq!(erased(&pool, "nobody").await, Erasure::Unknown);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn erase_cascades(pool: PgPool) {
        let alice = account(&pool, "alice").await;
        let bob = account(&pool, "bob").await;
        crate::session::open(&pool, &key("alice")).await.unwrap();
        sqlx::query("INSERT INTO groups VALUES ('log200', 'g01')")
            .execute(&pool)
            .await
            .unwrap();
        for statement in [
            "INSERT INTO group_members VALUES ('log200', $1, 'g01')",
            "INSERT INTO schedules (space, activity, account, opens_at) VALUES ('log200', 'sum', $1, now())",
            "INSERT INTO accommodations (space, account, extra_fixed) VALUES ('log200', $1, '30 minutes')",
            "INSERT INTO sittings (space, activity, account, release) VALUES ('log200', 'sum', $1, 'abc123')",
            r#"INSERT INTO drafts (author, space, activity, exercise, revision, work)
                VALUES ($1, 'log200', 'sum', 'sum', 1, '{"type":"code","language_pack":"python","files":[]}')"#,
            r#"INSERT INTO jobs (contract, kind, space, activity, exercise, release, author, work, state)
                VALUES (1, 'final', 'log200', 'sum', 'sum', 'abc123', $1, '{"type":"code","language_pack":"python","files":[]}', 'waiting')"#,
        ] {
            sqlx::query(statement)
                .bind(alice.uuid())
                .execute(&pool)
                .await
                .unwrap();
        }

        let expected = Erased {
            account: alice,
            identities: 1,
            sessions: 1,
            drafts: 1,
            runs: 1,
        };
        assert_eq!(erased(&pool, "alice").await, Erasure::Erased(expected));
        assert_eq!(rows(&pool, alice).await, [0; 8]);
        assert_eq!(accounts(&pool).await, 2);
        assert_eq!(rows(&pool, bob).await[0], 1);
    }

    #[test]
    fn refusal_says_why() {
        let refusal = Refusal::NotEnrolled.to_string();
        assert!(refusal.contains("not enrolled"), "{refusal}");
    }
}
