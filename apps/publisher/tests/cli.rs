use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/content")
}

fn publisher(args: &[&Path]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_publisher"))
        .args(args)
        .output()
}

fn text(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

#[test]
fn prints_release_dir() {
    let course = std::env::temp_dir().join("publisher-cli-test");
    let _ = fs::remove_dir_all(&course);
    let validated = publisher::validate(&examples()).unwrap();
    let proof = publisher::Proof::new(
        &validated,
        |_| publisher::PackDigest::of(b"pack"),
        BTreeMap::new(),
    );
    let proof_file = course.with_extension("proof.json");
    fs::write(&proof_file, serde_json::to_vec(&proof).unwrap()).unwrap();

    let output = publisher(&[
        Path::new("publish"),
        &examples(),
        &course,
        &proof_file,
        &course,
    ])
    .unwrap();

    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    let release = Path::new(stdout.trim_end());
    assert_eq!(release.parent(), Some(course.join("releases").as_path()));
    assert!(release.join("exercises/sum").is_dir());
}

#[test]
fn publish_needs_proof() {
    let course = std::env::temp_dir().join("publisher-cli-unproven");
    let _ = fs::remove_dir_all(&course);
    let proof = course.join("proof.json");

    let output = publisher(&[Path::new("publish"), &examples(), &course, &proof, &course]).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout), "");
    assert!(text(&output.stderr).starts_with(proof.to_str().unwrap()));
    assert!(!course.exists());
}

#[test]
fn examples_are_valid() {
    let output = publisher(&[Path::new("validate"), &examples()]).unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "");
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn validate_names_every_error() {
    let content = std::env::temp_dir().join("publisher-cli-invalid");
    let _ = fs::remove_dir_all(&content);
    for dir in ["activities", "exercises/a", "exercises/b"] {
        fs::create_dir_all(content.join(dir)).unwrap();
    }

    let output = publisher(&[Path::new("validate"), &content]).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout), "");
    let stderr = text(&output.stderr);
    for exercise in ["a", "b"] {
        let dir = content.join("exercises").join(exercise);
        let named = stderr
            .lines()
            .any(|line| line.starts_with(dir.to_str().unwrap()));
        assert!(named, "{stderr}");
    }
}

#[test]
fn unknown_command_shows_usage() {
    for args in [
        &[][..],
        &[Path::new("check"), &examples()],
        &[Path::new("validate")],
        &[Path::new("validate"), &examples(), Path::new("extra")],
        &[Path::new("publish"), &examples()],
        &[Path::new("publish"), &examples(), Path::new("course")],
        &[
            Path::new("publish"),
            &examples(),
            Path::new("course"),
            Path::new("proof.json"),
        ],
    ] {
        let output = publisher(args).unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(text(&output.stderr).starts_with("usage:"));
    }
}
