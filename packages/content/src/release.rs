//! Reader of a course's `current` release pointer (ADR-0005).

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use contracts::Id;

use crate::{Suites, errors::invalid};

/// Beside an exercise's statement: its visible case, as a JSON list of `contracts::VisibleCase`
pub const CASES: &str = "cases.json";

// The publisher wrote valid JSON (ADR-0005); a release published before it has none
pub fn published_cases(exercise: &Path) -> io::Result<Vec<u8>> {
    fs::read(exercise.join(CASES))
}

/// Beside an exercise's statement: the unit tests of each pack, in judging order (ADR-0045)
pub const SUITES: &str = "suites.json";

/// Empty when the exercise has no unit test
pub fn published_suites(exercise: &Path) -> io::Result<BTreeMap<Id, Suites>> {
    let file = exercise.join(SUITES);
    match fs::read(&file) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|error| invalid(&file, &error.to_string()))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error),
    }
}

/// One immutable release of a course: all that is read through it comes from the same publication
#[derive(Debug)]
pub struct Release {
    dir: PathBuf,
}

impl Release {
    pub fn active(course_dir: &Path) -> io::Result<Self> {
        let pointer = fs::read_to_string(course_dir.join("current"))?;
        let revision = pointer.trim();
        let is_hash = !revision.is_empty()
            && revision
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        is_hash.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid release pointer: {revision:?}"),
            )
        })?;
        Ok(Self {
            dir: course_dir.join("releases").join(revision),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, temp_dir};
    use std::assert_matches;

    #[test]
    fn suites_published_per_pack() {
        let exercise = temp_dir("release-suites");
        assert!(published_suites(&exercise).unwrap().is_empty());
        let json = r#"{"c":[{"visibility":"visible","file":"test_a.c","tests":["test_a"]}]}"#;
        fs::write(exercise.join(SUITES), json).unwrap();
        let suites = published_suites(&exercise).unwrap();
        assert_eq!(
            suites[&"c".parse::<Id>().unwrap()].as_slice()[0].path(),
            "visible/test_a.c"
        );
        fs::write(exercise.join(SUITES), "{").unwrap();
        let error = published_suites(&exercise).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    fn course_with_pointer(name: &str, pointer: &str) -> PathBuf {
        let course = temp_dir(name);
        fs::write(course.join("current"), pointer).unwrap();
        course
    }

    #[test]
    fn pointer_names_a_release_directory() {
        let course = course_with_pointer("release-valid", "ab12cd\n");
        assert_eq!(
            Release::active(&course).unwrap().dir(),
            course.join("releases").join("ab12cd")
        );
    }

    #[test]
    fn pointer_cannot_escape_the_course() {
        let course = course_with_pointer("release-escape", "../abc123");
        assert_invalid(Release::active(&course));
    }

    #[test]
    fn empty_pointer_is_invalid() {
        let course = course_with_pointer("release-empty", "\n");
        assert_invalid(Release::active(&course));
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
            Release::active(&course),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
    }
}
