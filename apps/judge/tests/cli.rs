use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{self, Command, Output},
};

use content::MANIFEST;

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
