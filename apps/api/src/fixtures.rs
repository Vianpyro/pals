//! Test fixtures shared by the API's modules

use contracts::AccountId;
use sqlx::PgPool;

use super::accounts;

pub(super) async fn account(pool: &PgPool, id: &str) -> AccountId {
    let mut connection = pool.acquire().await.unwrap();
    accounts::find_or_create(&mut connection, &id.parse().unwrap())
        .await
        .unwrap()
}
