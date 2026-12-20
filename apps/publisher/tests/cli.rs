use std::{
    borrow::Cow,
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

    let output = publisher(&[Path::new("publish"), &examples(), &course]).unwrap();

    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    let release = Path::new(stdout.trim_end());
    assert_eq!(release.parent(), Some(course.join("releases").as_path()));
    assert!(release.join("exercises/sum").is_dir());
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
    ] {
        let output = publisher(args).unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(text(&output.stderr).starts_with("usage:"));
    }
}
