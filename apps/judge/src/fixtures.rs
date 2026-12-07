//! Test fixtures shared by the judge's modules

use contracts::AccountId;
use sqlx::{PgPool, types::Uuid};

pub(crate) async fn account(pool: &PgPool, id: &str) -> AccountId {
    let account: Uuid = sqlx::query_scalar(
        r#"
            WITH linked AS (
                INSERT INTO identities (provider, subject, account)
                VALUES ('ets-ldap', $1, uuidv7())
                ON CONFLICT (provider, subject) DO NOTHING
                RETURNING account
            ), created AS (
                INSERT INTO accounts (id) SELECT account FROM linked
            )
            SELECT account FROM linked UNION ALL SELECT account FROM identities WHERE subject = $1
        "#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    account.into()
}
