//! Test fixtures shared by the API's modules

use std::{env, fs, path::Path};

use reqwest::{header, redirect::Policy};

use contracts::{AccountId, ProviderSlug, Subject};
use sqlx::PgPool;

use super::{
    accounts::{self, IdentityKey},
    directory::Directory,
    providers::Providers,
    session,
};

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

pub(super) fn key(id: &str) -> IdentityKey {
    IdentityKey {
        provider: PROVIDER.parse().unwrap(),
        subject: Subject::Ldap(id.parse().unwrap()),
    }
}

pub(super) async fn account(pool: &PgPool, id: &str) -> AccountId {
    provider(pool).await;
    let mut connection = pool.acquire().await.unwrap();
    accounts::find_or_create(&mut connection, &key(id))
        .await
        .unwrap()
}

pub(super) async fn token(pool: &PgPool, id: &str) -> String {
    account(pool, id).await;
    session::open(pool, &key(id)).await.unwrap()
}

// The owner of the spaces fixture, signed in through the dev directory
pub(super) async fn owner_token(pool: &PgPool) -> String {
    provider(pool).await;
    sqlx::query(
        "INSERT INTO identities (provider, protocol, subject, account) SELECT $1, 'ldap', 'owner', owner FROM spaces WHERE id = 'log200'",
    )
    .bind(PROVIDER)
    .execute(pool)
    .await
    .unwrap();
    session::open(pool, &key("owner")).await.unwrap()
}

pub(super) fn providers() -> Providers {
    let config = env::var("IDENTITY_CONFIG").unwrap();
    Providers::load(Path::new(&config)).unwrap()
}

pub(super) fn directory() -> Directory {
    providers().ldap.unwrap()
}

// Tests connect as a superuser, so this pool drops to the API's privileges
pub(super) async fn as_api(pool: &PgPool) -> PgPool {
    let options = pool
        .connect_options()
        .as_ref()
        .clone()
        .options([("role", "api")]);
    PgPool::connect_with(options).await.unwrap()
}

pub(super) fn ldap_only(directory: Option<Directory>) -> Providers {
    Providers {
        ldap: directory,
        oidc: Vec::new(),
    }
}

// Plays a student's browser at the dev container's Dex, through its login form and back with a code
pub(super) async fn signed_in_at_dex(authorize: &str) -> (String, String) {
    let ca = reqwest::Certificate::from_pem(&fs::read("/tls/ldap-ca.crt").unwrap()).unwrap();
    let browser = reqwest::Client::builder()
        .add_root_certificate(ca)
        .redirect(Policy::custom(|attempt| {
            if attempt.url().host_str() == Some("localhost") {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .unwrap();
    let form = browser.get(authorize).send().await.unwrap();
    let back = browser
        .post(form.url().clone())
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("login=etudiant3%40pals.local&password=pals-dev")
        .send()
        .await
        .unwrap();
    let location = back.headers()[header::LOCATION].to_str().unwrap();
    let callback = reqwest::Url::parse(location).unwrap();
    let query = |name: &str| {
        callback
            .query_pairs()
            .find(|(key, _)| key == name)
            .unwrap()
            .1
            .into_owned()
    };
    (query("code"), query("state"))
}
