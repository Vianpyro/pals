//! Test fixtures shared by the judge's modules

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::OnceLock,
};

use contracts::AccountId;
use sqlx::{PgPool, types::Uuid};

// log200 grades `sum`, `weekly` and `quiz`, timed; `drill` is practice in the current abc123 and
// graded in def456
pub(crate) fn courses() -> &'static Path {
    static COURSES: OnceLock<PathBuf> = OnceLock::new();
    COURSES.get_or_init(|| {
        let courses = env::temp_dir().join(format!("judge-courses-{}", process::id()));
        for (revision, drill) in [("abc123", ""), ("def456", "scale = [0, 100]\n")] {
            let release = courses.join("log200/releases").join(revision);
            fs::create_dir_all(release.join("exercises/sum")).unwrap();
            fs::create_dir_all(release.join("activities")).unwrap();
            for (activity, grading) in [
                ("sum", "scale = [0, 100]\n"),
                ("weekly", "scale = [0, 100]\n"),
                ("drill", drill),
                ("quiz", "minutes = 60\nscale = [0, 100]\n"),
            ] {
                let text =
                    format!("title = \"{activity}\"\n{grading}[[slots]]\npool = [\"sum\"]\n");
                fs::write(release.join(format!("activities/{activity}.toml")), text).unwrap();
            }
        }
        fs::write(courses.join("log200/current"), "abc123").unwrap();
        courses
    })
}

pub(crate) async fn account(pool: &PgPool, id: &str) -> AccountId {
    let account: Uuid = sqlx::query_scalar(
        r#"
            WITH pinned AS (
                INSERT INTO identity_providers (slug, protocol, anchor)
                VALUES ('dev', 'ldap', 'ldaps://ldap:6360/dc=pals,dc=local')
                ON CONFLICT DO NOTHING
            ), linked AS (
                INSERT INTO identities (provider, protocol, subject, account)
                VALUES ('dev', 'ldap', $1, uuidv7())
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
