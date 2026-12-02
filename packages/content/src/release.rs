//! Reader of a course's `current` release pointer (ADR-0005).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Beside an exercise's statement: its visible case, as a JSON list of `contracts::VisibleCase`
pub const CASES: &str = "cases.json";

// The publisher wrote valid JSON (ADR-0005); a release published before it has none
pub fn published_cases(exercise: &Path) -> io::Result<Vec<u8>> {
    fs::read(exercise.join(CASES))
}

pub fn active_release(course_dir: &Path) -> io::Result<PathBuf> {
    let pointer = fs::read_to_string(course_dir.join("current"))?;
    let revision = pointer.trim();
    let is_hash = !revision.is_empty()
        && revision
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    is_hash.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid release pointer: {revision:?}"),
        )
    })?;
    Ok(course_dir.join("releases").join(revision))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, temp_dir};
    use std::assert_matches;

    fn course_with_pointer(name: &str, pointer: &str) -> PathBuf {
        let course = temp_dir(name);
        fs::write(course.join("current"), pointer).unwrap();
        course
    }

    #[test]
    fn pointer_names_a_release_directory() {
        let course = course_with_pointer("release-valid", "ab12cd\n");
        assert_eq!(
            active_release(&course).unwrap(),
            course.join("releases").join("ab12cd")
        );
    }

    #[test]
    fn pointer_cannot_escape_the_course() {
        let course = course_with_pointer("release-escape", "../abc123");
        assert_invalid(active_release(&course));
    }

    #[test]
    fn empty_pointer_is_invalid() {
        let course = course_with_pointer("release-empty", "\n");
        assert_invalid(active_release(&course));
    }

    #[test]
    fn cases_are_read_as_published() {
        let exercise = temp_dir("release-cases");
        fs::write(exercise.join(CASES), "[]").unwrap();
        assert_eq!(published_cases(&exercise).unwrap(), b"[]");
    }

    #[test]
    fn release_without_cases_is_not_found() {
        let exercise = temp_dir("release-no-cases");
        assert_matches!(
            published_cases(&exercise),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
    }

    #[test]
    fn missing_pointer_is_not_found() {
        let course = temp_dir("release-missing");
        assert_matches!(
            active_release(&course),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
    }
}
