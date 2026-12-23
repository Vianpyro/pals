//! Immutable releases named by the hash of their content, and the `current` pointer (ADR-0005)

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::{Admitted, Projection};

pub fn publish(course: &Path, admitted: &Admitted) -> io::Result<PathBuf> {
    let revision = revision(admitted);
    let release = course.join("releases").join(&revision);
    if !release.try_exists()? {
        write_release(&release, &admitted.projection)?;
    }
    point_to(course, &revision)?;
    Ok(release)
}

fn revision(admitted: &Admitted) -> String {
    let mut hasher = Sha256::new();
    for (id, exercise) in &admitted.exercises {
        let id_path = Path::new(id.as_str());
        hash_file(&mut hasher, id_path, exercise.assessment.as_bytes());
        for (case, digest) in &admitted.generated[id] {
            hash_file(&mut hasher, &id_path.join(case.as_str()), digest.as_bytes());
        }
    }
    for (path, bytes) in &admitted.projection {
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
        Admitted, DataDigest,
        fixtures::{admitted, content_with_sum, temp_dir},
        validate,
    };
    use ::content::assessment::Data;

    fn proven(name: &str, statement: &str, expected: &str) -> Admitted {
        let content = content_with_sum(name);
        fs::create_dir_all(content.join("activities")).unwrap();
        let sum = content.join("exercises/sum");
        fs::write(sum.join("statement.md"), statement).unwrap();
        fs::write(sum.join("assessment/hidden/big.out"), expected).unwrap();
        admitted(validate(&content).unwrap())
    }

    #[test]
    fn pointer_names_the_published_release() {
        let course = temp_dir("release-pointer");
        let release = publish(&course, &proven("release-pointer-tests", "# Somme", "3")).unwrap();
        assert_eq!(content::Release::active(&course).unwrap().dir(), release);
        assert_eq!(
            fs::read_to_string(release.join("exercises/sum/statement.md")).unwrap(),
            "# Somme"
        );
    }

    #[test]
    fn unchanged_content_creates_no_release() {
        let course = temp_dir("release-unchanged");
        let content = proven("release-unchanged-tests", "# Somme", "3");
        let first = publish(&course, &content).unwrap();
        let second = publish(&course, &content).unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read_dir(course.join("releases")).unwrap().count(), 1);
    }

    #[test]
    fn changed_content_keeps_previous() {
        let course = temp_dir("release-changed");
        let old = publish(&course, &proven("release-changed-old", "# Somme", "3")).unwrap();
        let new = publish(&course, &proven("release-changed-new", "# Addition", "3")).unwrap();
        assert_ne!(old, new);
        assert!(old.is_dir());
        assert_eq!(content::Release::active(&course).unwrap().dir(), new);
    }

    #[test]
    fn hidden_test_names_release() {
        let course = temp_dir("release-hidden");
        let wrong = proven("release-hidden-wrong", "# Somme", "4");
        let fixed = proven("release-hidden-fixed", "# Somme", "3");
        assert_eq!(wrong.projection, fixed.projection);
        let old = publish(&course, &wrong).unwrap();
        let new = publish(&course, &fixed).unwrap();
        assert_ne!(old, new);
        assert!(old.is_dir());
        assert_eq!(content::Release::active(&course).unwrap().dir(), new);
    }

    #[test]
    fn generated_data_names_release() {
        let content = content_with_sum("release-generated");
        fs::create_dir_all(content.join("activities")).unwrap();
        let revision_with = |input: &str| {
            let digest = DataDigest::of(&Data {
                input: input.into(),
                expected: b"3".to_vec(),
            });
            let mut admitted = admitted(validate(&content).unwrap());
            let cases = admitted.generated.get_mut(&"sum".parse().unwrap()).unwrap();
            cases.insert("large".parse().unwrap(), digest);
            revision(&admitted)
        };
        assert_eq!(revision_with("1 2"), revision_with("1 2"));
        assert_ne!(revision_with("1 2"), revision_with("2 1"));
    }

    #[test]
    fn interrupted_run_leaves_nothing() {
        let course = temp_dir("release-interrupted");
        let content = proven("release-interrupted-tests", "# Somme", "3");
        let release = course.join("releases").join(revision(&content));
        let staging = release.with_extension("staging");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("stale"), "").unwrap();
        publish(&course, &content).unwrap();
        assert!(!release.join("stale").exists());
    }

    #[test]
    fn solution_keeps_release() {
        let course = temp_dir("release-solution");
        let content = content_with_sum("release-solution-tests");
        fs::create_dir_all(content.join("activities")).unwrap();
        let first = publish(&course, &admitted(validate(&content).unwrap())).unwrap();
        let main = content.join("exercises/sum/solution/python/main.py");
        fs::write(main, "print(1 + 2)\n").unwrap();
        let second = publish(&course, &admitted(validate(&content).unwrap())).unwrap();
        assert_eq!(first, second);
    }
}
