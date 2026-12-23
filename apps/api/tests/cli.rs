//! The operator's commands, run as the deployed binary

use std::{
    io::{self, Write},
    process::{Command, Output, Stdio},
};

use sqlx::{ConnectOptions, PgPool};

const SPACE: &str = "log200-a26";

/// What a command printed, or what it refused
fn api(pool: &PgPool, args: &[&str], input: &str) -> Result<String, String> {
    let output = run(pool, args, input).map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn run(pool: &PgPool, args: &[&str], input: &str) -> io::Result<Output> {
    let database = pool.connect_options().to_url_lossy();
    let mut child = Command::new(env!("CARGO_BIN_EXE_api"))
        .args(args)
        .env("DATABASE_URL", database.as_str())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // A command that reads no input may exit before this write
        let _ = stdin.write_all(input.as_bytes());
    }
    child.wait_with_output()
}

#[track_caller]
fn assert_refused(outcome: Result<String, String>, reason: &str) {
    assert!(
        matches!(&outcome, Err(error) if error.contains(reason)),
        "{outcome:?}"
    );
}

fn create(pool: &PgPool) -> Result<String, String> {
    let args = [
        "create-offering",
        SPACE,
        "log200",
        "a26",
        "Architecture",
        "dev:prof",
    ];
    api(pool, &args, "")
}

fn enroll(pool: &PgPool, lines: &str) -> Result<String, String> {
    let roster = format!("provider,subject,email,role\n{lines}");
    api(pool, &["enroll", SPACE], &roster)
}

async fn count(pool: &PgPool, query: &'static str) -> sqlx::Result<i64> {
    sqlx::query_scalar(query).fetch_one(pool).await
}

async fn open_session(pool: &PgPool, subject: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sessions (token_hash, provider, subject) VALUES (sha256('token'), 'dev', $1)",
    )
    .bind(subject)
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn unknown_command_is_refused(pool: PgPool) {
    assert_refused(api(&pool, &["enrol"], ""), "unknown command: enrol");
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn offering_is_created_once(pool: PgPool) {
    assert_eq!(create(&pool).unwrap(), "log200-a26: created\n");
    assert_eq!(
        create(&pool).unwrap(),
        "log200-a26: already exists, unchanged\n"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM spaces").await.unwrap(),
        1
    );
    assert_refused(api(&pool, &["create-offering", SPACE], ""), "usage: api");
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn enroll_reads_the_roster(pool: PgPool) {
    create(&pool).unwrap();
    let lines = "dev,etudiant1,,student\ndex,,etudiant3@pals.local,student\n";
    assert_eq!(
        enroll(&pool, lines).unwrap(),
        "log200-a26: 1 members, 1 waiting for their first sign-in, 0 conflicts\n\
         waiting: dex:etudiant3@pals.local\n"
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM pending_enrollments")
            .await
            .unwrap(),
        1
    );
    assert_refused(enroll(&pool, ""), "an empty roster would remove everyone");
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn revoke_ends_the_sessions(pool: PgPool) {
    create(&pool).unwrap();
    open_session(&pool, "prof").await.unwrap();
    let revoke = |person: &str| api(&pool, &["accounts", "revoke", person], "");
    assert_eq!(revoke("dev:prof").unwrap(), "1 sessions revoked\n");
    assert_eq!(
        count(&pool, "SELECT count(*) FROM sessions").await.unwrap(),
        0
    );
    assert_refused(revoke("dev:nobody"), "no account has this identity");
    assert_refused(
        revoke("ets:prof"),
        "identity.toml declares no such provider",
    );
    assert_refused(api(&pool, &["accounts", "revoke"], ""), "usage: api");
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn delete_needs_no_roster(pool: PgPool) {
    create(&pool).unwrap();
    enroll(&pool, "dev,etudiant1,,student\ndev,etudiant2,,student\n").unwrap();
    let delete = || api(&pool, &["accounts", "delete", "dev:etudiant1"], "");
    assert_refused(delete(), "still enrolled in log200-a26");
    enroll(&pool, "dev,etudiant2,,student\n").unwrap();
    open_session(&pool, "etudiant1").await.unwrap();
    let erased = delete().unwrap();
    assert!(
        erased.ends_with(": erased with 1 identities, 1 sessions, 0 drafts, 0 runs\n"),
        "{erased}"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM identities WHERE subject = 'etudiant1'"
        )
        .await
        .unwrap(),
        0
    );
    assert_refused(delete(), "no account has this identity");
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn provider_is_revoked_and_reinstated(pool: PgPool) {
    create(&pool).unwrap();
    open_session(&pool, "prof").await.unwrap();
    let run = |command: &str, slug: &str| api(&pool, &["providers", command, slug], "");
    assert_eq!(run("revoke", "dev").unwrap(), "dev: 1 sessions revoked\n");
    assert_refused(run("revoke", "ets"), "ets: no provider has this slug");
    assert_refused(run("reinstate", "dev"), "dev is not retired");
    assert_refused(run("reinstate", "ets"), "no provider named ets");
    sqlx::query("UPDATE identity_providers SET retired_at = now() WHERE slug = 'dev'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(run("reinstate", "dev").unwrap(), "dev: reinstated\n");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM identity_providers WHERE retired_at IS NOT NULL"
        )
        .await
        .unwrap(),
        0
    );
}

#[sqlx::test(migrations = "../../db/migrations")]
#[ignore = "needs PostgreSQL"]
async fn repoint_moves_the_anchor(pool: PgPool) {
    create(&pool).unwrap();
    let repoint = |slug: &str| {
        api(
            &pool,
            &["providers", "repoint", slug, "ldaps://moved/dc=x"],
            "",
        )
    };
    assert_eq!(
        repoint("dev").unwrap(),
        "dev: ldaps://ldap:6360/dc=pals,dc=local -> ldaps://moved/dc=x\n"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM identity_providers WHERE anchor = 'ldaps://moved/dc=x'"
        )
        .await
        .unwrap(),
        1
    );
    assert_refused(repoint("ets"), "no provider is named ets");
    assert_refused(
        api(&pool, &["providers", "repoint", "dev"], ""),
        "usage: api",
    );
}
