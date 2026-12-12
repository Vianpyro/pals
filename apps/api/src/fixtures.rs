//! Test fixtures shared by the API's modules

use std::{env, path::Path};

use contracts::{AccountId, ProviderSlug};
use sqlx::PgPool;

use super::{accounts, directory::Directory, providers::Providers};

// The dev container's directory, as identity.toml pins it
pub(super) const PROVIDER: &str = "dev";
pub(super) const ANCHOR: &str = "ldaps://ldap:6360/dc=pals,dc=local";

pub(super) async fn provider(pool: &PgPool) -> ProviderSlug {
    sqlx::query(
        "INSERT INTO identity_providers (slug, protocol, anchor) VALUES ($1, 'ldap', $2) ON CONFLICT DO NOTHING",
    )
    .bind(PROVIDER)
    .bind(ANCHOR)
    .execute(pool)
    .await
    .unwrap();
    PROVIDER.parse().unwrap()
}

pub(super) async fn account(pool: &PgPool, id: &str) -> AccountId {
    let provider = provider(pool).await;
    let mut connection = pool.acquire().await.unwrap();
    accounts::find_or_create(&mut connection, &provider, &id.parse().unwrap())
        .await
        .unwrap()
}

// The dev container's directory, from the identity.toml its environment names
pub(super) fn directory() -> Directory {
    let config = env::var("IDENTITY_CONFIG").unwrap();
    Providers::load(Path::new(&config)).unwrap().ldap.unwrap()
}
