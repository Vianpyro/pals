//! The account behind each directory identity, created the first time the platform meets it (ADR-0049)

use contracts::{AccountId, DirectoryId, ProviderSlug};
use sqlx::PgConnection;

pub(super) async fn find_or_create(
    connection: &mut PgConnection,
    provider: &ProviderSlug,
    person: &DirectoryId,
) -> sqlx::Result<AccountId> {
    let created = sqlx::query_scalar!(
        r#"
            WITH linked AS (
                INSERT INTO identities (provider, protocol, subject, account)
                VALUES ($1, 'ldap', $2, uuidv7())
                ON CONFLICT (provider, subject) DO NOTHING
                RETURNING account
            )
            INSERT INTO accounts (id) SELECT account FROM linked
            RETURNING id
        "#,
        provider.as_str(),
        person.as_str()
    )
    .fetch_optional(&mut *connection)
    .await?;

    let account = match created {
        Some(account) => account,
        None => {
            sqlx::query_scalar!(
                "SELECT account FROM identities WHERE provider = $1 AND subject = $2",
                provider.as_str(),
                person.as_str()
            )
            .fetch_one(connection)
            .await?
        }
    };
    Ok(account.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{account, provider};
    use sqlx::PgPool;
    use std::time::Duration;

    fn person(id: &str) -> DirectoryId {
        id.parse().unwrap()
    }

    async fn accounts(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM accounts")
            .fetch_one(pool)
            .await
            .unwrap()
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
        let provider = provider(&pool).await;
        let mut transaction = pool.begin().await.unwrap();
        let first = find_or_create(&mut transaction, &provider, &person("etudiant1"))
            .await
            .unwrap();
        let (second, ()) = tokio::join!(account(&pool, "etudiant1"), async {
            blocked(&pool).await;
            transaction.commit().await.unwrap();
        });
        assert_eq!(second, first);
        assert_eq!(accounts(&pool).await, 1);
    }

    // Tests connect as a superuser: sign in with the API's privileges instead
    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn api_role_finds_and_creates(pool: PgPool) {
        let provider = provider(&pool).await;
        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE api")
            .execute(&mut *transaction)
            .await
            .unwrap();
        let person = person("etudiant1");
        let created = find_or_create(&mut transaction, &provider, &person)
            .await
            .unwrap();
        let found = find_or_create(&mut transaction, &provider, &person)
            .await
            .unwrap();
        assert_eq!(found, created);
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
}
