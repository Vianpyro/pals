//! What a release names without showing it: each exercise's manifest and assessment (ADR-0044)

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use content::MANIFEST;
use sha2::{Digest, Sha256};

use crate::{exercises, release::hash_file};

/// Only a digest, so whatever writes a release has no hidden test to leak
#[derive(Debug, PartialEq, Eq)]
pub struct AssessmentDigest([u8; 32]);

impl AssessmentDigest {
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Covers every file of the content that the judge reads
pub fn assessment_digest(content: &Path) -> io::Result<AssessmentDigest> {
    let mut files = BTreeSet::new();
    for exercise in exercises(content)?.into_values() {
        for part in [MANIFEST, "assessment"] {
            add_files(exercise.join(part), &mut files)?;
        }
    }

    let mut hasher = Sha256::new();
    for file in files {
        let path = file.strip_prefix(content).map_err(io::Error::other)?;
        hash_file(&mut hasher, path, &fs::read(&file)?);
    }
    Ok(AssessmentDigest(hasher.finalize().into()))
}

// Links are refused because their target can change without changing the digest
fn add_files(path: PathBuf, files: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    let kind = fs::symlink_metadata(&path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?
        .file_type();
    if kind.is_dir() {
        for entry in fs::read_dir(path)? {
            add_files(entry?.path(), files)?;
        }
    } else if kind.is_file() {
        files.insert(path);
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: not a file or a directory", path.display()),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, content_with_sum};
    use content::MANIFEST;

    fn changed(name: &str, change: impl FnOnce(&Path)) -> bool {
        let content = content_with_sum(name);
        let before = assessment_digest(&content).unwrap();
        change(&content.join("exercises/sum"));
        before != assessment_digest(&content).unwrap()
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
        let here = assessment_digest(&content_with_sum("digest-here")).unwrap();
        let there = assessment_digest(&content_with_sum("digest-there")).unwrap();
        assert_eq!(here, there);
    }

    #[test]
    fn missing_manifest_is_named() {
        let content = content_with_sum("digest-no-manifest");
        let manifest = content.join("exercises/sum").join(MANIFEST);
        fs::remove_file(&manifest).unwrap();
        let error = assessment_digest(&content).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains(manifest.to_str().unwrap()));
    }

    #[cfg(unix)]
    #[test]
    fn linked_test_is_refused() {
        let content = content_with_sum("digest-link");
        let link = content.join("exercises/sum/assessment/c");
        std::os::unix::fs::symlink(std::env::temp_dir(), link).unwrap();
        assert_invalid(assessment_digest(&content));
    }
}
