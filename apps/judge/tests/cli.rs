use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{self, Command, Output},
};

use content::MANIFEST;
use sqlx::{ConnectOptions, PgPool};

// `sum` with a Python reference and its hidden output unwritten
fn unwritten(name: &str) -> io::Result<PathBuf> {
    let content = env::temp_dir().join(format!("judge-cli-{name}-{}", process::id()));
    let _ = fs::remove_dir_all(&content);
    for (path, text) in [
        ("statement.md", "# Somme"),
        (MANIFEST, "title = \"Somme\"\n[code]\ntime_ms = 2000\n"),
        ("assessment/hidden/cases.toml", "[[case]]\nname = \"big\"\n"),
        ("assessment/hidden/big.in", "1 2"),
        ("solution/python/main.py", "print(3)\n"),
    ] {
        let file = content.join("exercises/sum").join(path);
        fs::create_dir_all(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        fs::write(file, text)?;
    }
    fs::create_dir_all(content.join("activities"))?;
    Ok(content)
}

fn judge(args: &[&str], content: &Path, proof: &Path) -> io::Result<Output> {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/languages");
    Command::new(env!("CARGO_BIN_EXE_judge"))
        .args(args)
        .args([content, &packs, proof])
        .output()
}

#[test]
fn prove_names_unwritten() {
    let content = unwritten("prove").unwrap();
    let proof = content.with_extension("proof");
    let output = judge(&["prove"], &content, &proof).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("big.out: unwritten"), "{stderr}");
    assert!(!proof.exists());
}

#[ignore = "needs Docker with runsc"]
#[test]
fn fix_writes_then_proves() {
    let content = unwritten("fix").unwrap();
    let proof = content.with_extension("proof");
    let _ = fs::remove_dir_all(&proof);
    let output = judge(&["prove", "--fix"], &content, &proof).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let out = content.join("exercises/sum/assessment/hidden/big.out");
    assert_eq!(fs::read_to_string(out).unwrap(), "3\n");
    assert!(proof.join("proof.json").is_file());
    assert!(proof.join("generated/visible").is_dir());
}

#[test]
fn work_needs_database() {
    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("judge: environment variable not found"),
        "{stderr}"
    );
}

#[sqlx::test(
    migrations = "../../db/migrations",
    fixtures(path = "../../../db/fixtures", scripts("spaces"))
)]
#[ignore = "needs PostgreSQL"]
async fn open_sittings_are_printed(pool: PgPool) {
    for statement in [
        "INSERT INTO member_roles VALUES ('log200', '00000000-0000-0000-0000-000000000001', 'student')",
        "INSERT INTO schedules (space, activity, opens_at) VALUES ('log200', 'exam', now() - interval '1 hour')",
        "INSERT INTO sittings (space, activity, release) VALUES ('log200', 'exam', 'abc123')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    let courses = env::temp_dir().join(format!("judge-cli-sittings-{}", process::id()));
    let release = courses.join("log200/releases/abc123");
    let activities = release.join("activities");
    fs::create_dir_all(&activities).unwrap();
    fs::create_dir_all(release.join("exercises/sum")).unwrap();
    let exam = "title = \"Examen\"\nscale = [0, 100]\n[[slots]]\npool = [\"sum\"]\n";
    fs::write(activities.join("exam.toml"), exam).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .arg("sittings")
        .env(
            "DATABASE_URL",
            pool.connect_options().to_url_lossy().as_str(),
        )
        .env("COURSES", &courses)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(output.stdout, b"log200 exam space\n");
}
