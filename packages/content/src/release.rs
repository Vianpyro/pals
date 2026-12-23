//! Reader of a course's `current` release pointer (ADR-0005).

use std::{
    collections::BTreeMap,
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
    str::FromStr,
};

use contracts::Id;
use serde::{Deserialize, Serialize};

use crate::{Manifest, Suites, Title, errors::invalid};

/// The part of an exercise's manifest a student may read, published beside its statement
pub const PUBLIC_MANIFEST: &str = "exercise.json";

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicManifest {
    pub title: Title,
}

impl From<&Manifest> for PublicManifest {
    fn from(manifest: &Manifest) -> Self {
        Self {
            title: manifest.title.clone(),
        }
    }
}

pub(crate) fn public_manifest(exercise: &Path) -> io::Result<PublicManifest> {
    let file = exercise.join(PUBLIC_MANIFEST);
    serde_json::from_slice(&fs::read(&file)?).map_err(|error| invalid(&file, &error.to_string()))
}

/// An exercise's visible cases beside its statement, as a JSON list of `contracts::VisibleCase`
pub const CASES: &str = "cases.json";

// Read raw because the publisher wrote valid JSON (ADR-0005). A release published before this file existed has none
pub fn published_cases(exercise: &Path) -> io::Result<Vec<u8>> {
    fs::read(exercise.join(CASES))
}

/// The unit tests of each pack in judging order, beside an exercise's statement (ADR-0045)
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

/// The hash that names a release, safe to put in a server path
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Revision(String);

impl Revision {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Revision {
    type Err = InvalidRevision;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let is_hash = !value.is_empty()
            && value
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        is_hash
            .then(|| Self(value.to_owned()))
            .ok_or_else(|| InvalidRevision(value.to_owned()))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidRevision(String);

impl fmt::Display for InvalidRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid release revision: {:?}", self.0)
    }
}

impl Error for InvalidRevision {}

/// One immutable release of a course. Everything read through it comes from the same publication
#[derive(Debug)]
pub struct Release {
    revision: Revision,
    dir: PathBuf,
}

impl Release {
    pub fn active(course_dir: &Path) -> io::Result<Self> {
        let pointer = fs::read_to_string(course_dir.join("current"))?;
        let revision: Revision = pointer
            .trim()
            .parse()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(Self::at(course_dir, revision))
    }

    /// The release a job recorded, active or not
    pub fn at(course_dir: &Path, revision: Revision) -> Self {
        Self {
            dir: course_dir.join("releases").join(revision.as_str()),
            revision,
        }
    }

    pub fn revision(&self) -> &Revision {
        &self.revision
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
        let release = Release::active(&course).unwrap();
        assert_eq!(release.revision().as_str(), "ab12cd");
        assert_eq!(release.dir(), course.join("releases").join("ab12cd"));
    }

    #[test]
    fn revision_names_a_release_directory() {
        let course = temp_dir("release-at");
        let release = Release::at(&course, "ef34".parse().unwrap());
        assert_eq!(release.revision().as_str(), "ef34");
        assert_eq!(release.dir(), course.join("releases").join("ef34"));
    }

    #[test]
    fn revision_is_lowercase_hex() {
        assert_eq!("09af".parse::<Revision>().unwrap().as_str(), "09af");
        for value in ["", "09AF", "abcg", "ab/cd", "..", "ab\n"] {
            assert_eq!(
                value.parse::<Revision>(),
                Err(InvalidRevision(value.to_owned()))
            );
        }
    }

    #[test]
    fn revision_error_quotes_value() {
        assert_eq!(
            InvalidRevision("../a".to_owned()).to_string(),
            r#"invalid release revision: "../a""#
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
    fn public_manifest_is_checked() {
        let exercise = temp_dir("release-manifest");
        let published = |json: &str| {
            fs::write(exercise.join(PUBLIC_MANIFEST), json).unwrap();
            public_manifest(&exercise)
        };
        let title = "Somme".to_owned().try_into().unwrap();
        assert_eq!(
            published(r#"{"title":"Somme"}"#).unwrap(),
            PublicManifest { title }
        );
        assert_invalid(published(r#"{"title":" "}"#));
        assert_invalid(published("{"));
    }

    #[test]
    fn missing_pointer_is_not_found() {
        let course = temp_dir("release-missing");
        assert_matches!(
            Release::active(&course),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
    }

    #[test]
    fn unreadable_suites_are_an_error() {
        let file = temp_dir("release-suites-unreadable").join("exercise");
        fs::write(&file, "").unwrap();
        let error = published_suites(&file).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotADirectory);
    }
}
