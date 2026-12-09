use std::{fs, path::Path, process::Command};

#[test]
fn prints_release_dir() {
    let course = std::env::temp_dir().join("publisher-cli-test");
    let _ = fs::remove_dir_all(&course);
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/content");

    let output = Command::new(env!("CARGO_BIN_EXE_publisher"))
        .args([&content, &course])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let release = Path::new(str::from_utf8(&output.stdout).unwrap().trim_end());
    assert_eq!(release.parent(), Some(course.join("releases").as_path()));
    assert!(release.join("exercises/sum").is_dir());
}
