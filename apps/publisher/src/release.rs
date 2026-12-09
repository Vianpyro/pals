//! Immutable releases named by the hash of their content, and the `current` pointer (ADR-0005)

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::{AssessmentDigest, Projection};

pub fn publish(
    course: &Path,
    projection: &Projection,
    assessment: &AssessmentDigest,
) -> io::Result<PathBuf> {
    let revision = revision(projection, assessment);
    let release = course.join("releases").join(&revision);
    if !release.try_exists()? {
        write_release(&release, projection)?;
    }
    point_to(course, &revision)?;
    Ok(release)
}

fn revision(projection: &Projection, assessment: &AssessmentDigest) -> String {
    let mut hasher = Sha256::new();
    hasher.update(assessment.as_bytes());
    for (path, bytes) in projection {
        hash_file(&mut hasher, path, bytes);
    }
    hex::encode(hasher.finalize())
}

// Length-prefixed so two different sets of files never feed the hash the same bytes
pub(crate) fn hash_file(hasher: &mut Sha256, path: &Path, bytes: &[u8]) {
    for part in [path.as_os_str().as_encoded_bytes(), bytes] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
}

fn write_release(release: &Path, projection: &Projection) -> io::Result<()> {
    let staging = release.with_extension("staging");
    if let Err(error) = fs::remove_dir_all(&staging)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    fs::create_dir_all(&staging)?;
    for (path, bytes) in projection {
        let file = staging.join(path);
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(file, bytes)?;
    }
    fs::rename(staging, release)
}

fn point_to(course: &Path, revision: &str) -> io::Result<()> {
    let staging = course.join("current.staging");
    fs::write(&staging, revision)?;
    fs::rename(staging, course.join("current"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        assessment_digest,
        fixtures::{content_with_sum, temp_dir},
    };

    fn digest_of(name: &str, expected: &str) -> AssessmentDigest {
        let content = content_with_sum(name);
        let output = content.join("exercises/sum/assessment/hidden/big.out");
        fs::write(output, expected).unwrap();
        assessment_digest(&content).unwrap()
    }

    fn projection_of(statement: &str) -> Projection {
        Projection::from([(
            PathBuf::from("exercises/sum/statement.md"),
            statement.as_bytes().to_vec(),
        )])
    }

    #[test]
    fn pointer_names_the_published_release() {
        let course = temp_dir("release-pointer");
        let digest = digest_of("release-pointer-tests", "3");
        let release = publish(&course, &projection_of("# Somme"), &digest).unwrap();
        assert_eq!(content::Release::active(&course).unwrap().dir(), release);
        assert_eq!(
            fs::read_to_string(release.join("exercises/sum/statement.md")).unwrap(),
            "# Somme"
        );
    }

    #[test]
    fn unchanged_content_creates_no_release() {
        let course = temp_dir("release-unchanged");
        let digest = digest_of("release-unchanged-tests", "3");
        let first = publish(&course, &projection_of("# Somme"), &digest).unwrap();
        let second = publish(&course, &projection_of("# Somme"), &digest).unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read_dir(course.join("releases")).unwrap().count(), 1);
    }

    #[test]
    fn changed_content_keeps_previous() {
        let course = temp_dir("release-changed");
        let digest = digest_of("release-changed-tests", "3");
        let old = publish(&course, &projection_of("# Somme"), &digest).unwrap();
        let new = publish(&course, &projection_of("# Addition"), &digest).unwrap();
        assert_ne!(old, new);
        assert!(old.is_dir());
        assert_eq!(content::Release::active(&course).unwrap().dir(), new);
    }

    #[test]
    fn hidden_test_names_release() {
        let course = temp_dir("release-hidden");
        let projection = projection_of("# Somme");
        let wrong = digest_of("release-hidden-wrong", "4");
        let fixed = digest_of("release-hidden-fixed", "3");
        let old = publish(&course, &projection, &wrong).unwrap();
        let new = publish(&course, &projection, &fixed).unwrap();
        assert_ne!(old, new);
        assert!(old.is_dir());
        assert_eq!(content::Release::active(&course).unwrap().dir(), new);
    }

    #[test]
    fn interrupted_run_leaves_nothing() {
        let course = temp_dir("release-interrupted");
        let projection = projection_of("# Somme");
        let digest = digest_of("release-interrupted-tests", "3");
        let release = course.join("releases").join(revision(&projection, &digest));
        let staging = release.with_extension("staging");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("stale"), "").unwrap();
        publish(&course, &projection, &digest).unwrap();
        assert!(!release.join("stale").exists());
    }
}
