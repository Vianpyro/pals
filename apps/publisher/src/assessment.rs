//! What a release names without showing it: each exercise's manifest and assessment (ADR-0044)

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use content::MANIFEST;
use sha2::{Digest, Sha256};

use crate::{Failure, release::hash_file};

/// Only a digest, so whatever writes a release has no hidden test to leak
#[derive(Debug, PartialEq, Eq)]
pub struct AssessmentDigest([u8; 32]);

impl AssessmentDigest {
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Covers every file of the exercise that the judge reads
pub(crate) fn assessment_digest(exercise: &Path) -> Result<AssessmentDigest, Failure> {
    let mut files = BTreeSet::new();
    for part in [MANIFEST, "assessment"] {
        add_files(exercise.join(part), &mut files)?;
    }

    let mut hasher = Sha256::new();
    for file in files {
        let path = file.strip_prefix(exercise).map_err(io::Error::other)?;
        hash_file(&mut hasher, path, &fs::read(&file)?);
    }
    Ok(AssessmentDigest(hasher.finalize().into()))
}

// Links are refused because their target can change without changing the digest
fn add_files(path: PathBuf, files: &mut BTreeSet<PathBuf>) -> Result<(), Failure> {
    let kind = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata.file_type(),
        // The projection refuses a missing manifest or assessment, with its place
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            let named = io::Error::new(error.kind(), format!("{}: {error}", path.display()));
            return Err(named.into());
        }
    };
    if kind.is_dir() {
        for entry in fs::read_dir(path)? {
            add_files(entry?.path(), files)?;
        }
    } else if kind.is_file() {
        files.insert(path);
    } else {
        return Err(Failure::invalid(&path, "not a file or a directory"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Failure,
        fixtures::{assert_invalid, content_with_sum},
    };
    use content::MANIFEST;

    fn digest(content: &Path) -> Result<AssessmentDigest, Failure> {
        assessment_digest(&content.join("exercises/sum"))
    }

    fn changed(name: &str, change: impl FnOnce(&Path)) -> bool {
        let content = content_with_sum(name);
        let before = digest(&content).unwrap();
        change(&content.join("exercises/sum"));
        before != digest(&content).unwrap()
    }

    #[test]
    fn expected_output_changes_digest() {
        assert!(changed("digest-output", |sum| {
            fs::write(sum.join("assessment/hidden/big.out"), "4").unwrap();
        }));
    }

    #[test]
    fn manifest_changes_digest() {
        assert!(changed("digest-manifest", |sum| {
            fs::write(
                sum.join(MANIFEST),
                "title = \"Somme\"\n[code]\ntime_ms = 500\n",
            )
            .unwrap();
        }));
    }

    #[test]
    fn renamed_case_changes_digest() {
        assert!(changed("digest-renamed", |sum| {
            let hidden = sum.join("assessment/hidden");
            fs::rename(hidden.join("big.in"), hidden.join("large.in")).unwrap();
        }));
    }

    #[test]
    fn nested_test_changes_digest() {
        assert!(changed("digest-nested", |sum| {
            let hidden = sum.join("assessment/c/hidden");
            fs::create_dir_all(&hidden).unwrap();
            fs::write(hidden.join("test_sum.c"), "void test_sum(void) {}").unwrap();
        }));
    }

    #[test]
    fn moved_boundary_changes_digest() {
        assert!(changed("digest-boundary", |sum| {
            let hidden = sum.join("assessment/hidden");
            fs::write(hidden.join("big.in"), "1 ").unwrap();
            fs::write(hidden.join("big.out"), "23").unwrap();
        }));
    }

    #[test]
    fn solution_keeps_digest() {
        assert!(!changed("digest-solution", |sum| {
            fs::create_dir_all(sum.join("solution/python")).unwrap();
            fs::write(sum.join("solution/python/main.py"), "pass").unwrap();
        }));
    }

    #[test]
    fn digest_ignores_location() {
        let here = digest(&content_with_sum("digest-here")).unwrap();
        let there = digest(&content_with_sum("digest-there")).unwrap();
        assert_eq!(here, there);
    }

    #[cfg(unix)]
    #[test]
    fn linked_test_is_refused() {
        let content = content_with_sum("digest-link");
        let link = content.join("exercises/sum/assessment/c");
        std::os::unix::fs::symlink(std::env::temp_dir(), &link).unwrap();
        let found = assert_invalid(digest(&content));
        assert_eq!(found.as_slice()[0].file, link);
    }

    #[test]
    fn unreadable_exercise_is_io() {
        let content = content_with_sum("digest-unreadable");
        let file = content.join("exercises/sum/statement.md");
        std::assert_matches!(assessment_digest(&file), Err(Failure::Io(_)));
    }
}
