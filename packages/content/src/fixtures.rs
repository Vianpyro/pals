//! Test fixtures shared by the content modules.

use std::{assert_matches, fmt::Debug, fs, io, path::PathBuf};

use contracts::AccountId;
use uuid::Uuid;

use crate::{GroupWindow, PUBLIC_MANIFEST, Window};

pub(crate) const ACTIVITY: &str = r#"
title = "Weekly contest"
minutes = 120
[[slots]]
pool = ["a", "b"]
[[slots]]
pool = ["c"]
[[slots]]
pool = ["d"]
"#;

pub(crate) fn g01(window: Window) -> Option<GroupWindow> {
    Some(GroupWindow {
        id: "g01".parse().unwrap(),
        window,
    })
}

pub(crate) fn g01_a(window: Window) -> Option<GroupWindow> {
    Some(GroupWindow {
        id: "g01-a".parse().unwrap(),
        window,
    })
}

pub(crate) fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("content-test-{name}"));
    let _ = fs::remove_dir_all(&dir); // left by a previous run
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn course_with_activity(name: &str, activity: &str) -> PathBuf {
    let course = temp_dir(name);
    fs::write(course.join("current"), "abc123").unwrap();
    let release = course.join("releases/abc123");
    for exercise in ["a", "b", "c", "d"] {
        let dir = release.join("exercises").join(exercise);
        fs::create_dir_all(&dir).unwrap();
        let manifest = format!(r#"{{"title":"Exercise {exercise}"}}"#);
        fs::write(dir.join(PUBLIC_MANIFEST), manifest).unwrap();
    }
    fs::create_dir_all(release.join("activities")).unwrap();
    fs::write(release.join("activities/weekly.toml"), activity).unwrap();
    course
}

#[track_caller]
pub(crate) fn assert_invalid<T: Debug>(result: io::Result<T>) {
    assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
}

pub(crate) fn student(n: u128) -> AccountId {
    Uuid::from_u128(n).into()
}
