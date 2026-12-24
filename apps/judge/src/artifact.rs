//! What a proof leaves: `proof.json` and the data it generated, whole or not at all (ADR-0048, D56)

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use content::{
    Visibility,
    assessment::{Data, Generated},
};
use contracts::Id;
use publisher::Proof;

const PROOF: &str = "proof.json";

#[derive(Debug)]
pub struct Artifact {
    dir: PathBuf,
    staging: PathBuf,
}

impl Artifact {
    /// Replaces only an earlier proof, since `dir` may name the author's own directory
    pub fn create(dir: &Path) -> io::Result<Self> {
        let refused = |why| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{}: {why}", dir.display()),
            )
        };
        let mut staging = dir
            .file_name()
            .ok_or_else(|| refused("names no directory"))?
            .to_owned();
        if dir.try_exists()? && !dir.join(PROOF).is_file() {
            return Err(refused("exists and holds no proof"));
        }
        staging.push(".staging");
        let artifact = Self {
            dir: dir.to_path_buf(),
            staging: dir.with_file_name(staging),
        };
        remove(&artifact.staging)?;
        for visibility in [Visibility::Visible, Visibility::Hidden] {
            fs::create_dir_all(Generated::within(&artifact.staging, visibility).dir())?;
        }
        Ok(artifact)
    }

    pub fn add(
        &self,
        visibility: Visibility,
        exercise: &Id,
        case: &Id,
        data: &Data,
    ) -> io::Result<()> {
        let generated = Generated::within(&self.staging, visibility);
        fs::create_dir_all(generated.dir().join(exercise.as_str()))?;
        let [input, expected] = generated.files(exercise, case);
        fs::write(input, &data.input)?;
        fs::write(expected, &data.expected)
    }

    pub fn finish(self, proof: &Proof) -> io::Result<()> {
        fs::write(self.staging.join(PROOF), serde_json::to_vec(proof)?)?;
        remove(&self.dir)?;
        fs::rename(&self.staging, &self.dir)
    }
}

impl Drop for Artifact {
    fn drop(&mut self) {
        if let Err(error) = remove(&self.staging) {
            eprintln!("judge: {}: {error}", self.staging.display());
        }
    }
}

fn remove(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, env, process};

    use super::*;
    use publisher::PackDigest;

    fn root(name: &str) -> PathBuf {
        let root = env::temp_dir().join(format!("judge-artifact-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn proof() -> Proof {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/content");
        let validated = publisher::validate(&examples).unwrap();
        Proof::new(&validated, |_| PackDigest::of(b"pack"), BTreeMap::new())
    }

    fn names(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn finished_artifact_is_whole() {
        let root = root("whole");
        let dir = root.join("proof");
        let artifact = Artifact::create(&dir).unwrap();
        assert!(!dir.exists());
        artifact.finish(&proof()).unwrap();
        assert_eq!(names(&root), ["proof"]);
        assert_eq!(names(&dir), ["generated", "proof.json"]);
        assert_eq!(names(&dir.join("generated")), ["hidden", "visible"]);
        assert_eq!(Proof::read(&dir.join(PROOF)).unwrap(), proof());
    }

    #[test]
    fn added_data_is_read() {
        let dir = root("added").join("proof");
        let data = Data {
            input: b"1 2".to_vec(),
            expected: b"3".to_vec(),
        };
        let (sum, large) = ("sum".parse().unwrap(), "large".parse().unwrap());
        let artifact = Artifact::create(&dir).unwrap();
        artifact
            .add(Visibility::Hidden, &sum, &large, &data)
            .unwrap();
        artifact.finish(&proof()).unwrap();
        let hidden = Generated::within(&dir, Visibility::Hidden);
        assert_eq!(hidden.read(&sum, &large).unwrap(), data);
        assert_eq!(names(&dir.join("generated/visible")), [""; 0]);
    }

    #[test]
    fn unfinished_artifact_leaves_nothing() {
        let root = root("unfinished");
        drop(Artifact::create(&root.join("proof")).unwrap());
        assert_eq!(names(&root), [""; 0]);
    }

    #[test]
    fn earlier_proof_is_replaced() {
        let root = root("replaced");
        let dir = root.join("proof");
        Artifact::create(&dir).unwrap().finish(&proof()).unwrap();
        fs::write(dir.join("generated/hidden/stale"), "").unwrap();
        fs::create_dir_all(root.join("proof.staging/crashed")).unwrap();
        Artifact::create(&dir).unwrap().finish(&proof()).unwrap();
        assert_eq!(names(&dir), ["generated", "proof.json"]);
        assert_eq!(names(&dir.join("generated/hidden")), [""; 0]);
    }

    #[test]
    fn other_directory_is_kept() {
        let root = root("kept");
        fs::write(root.join("notes"), "").unwrap();
        let error = Artifact::create(&root).unwrap_err();
        assert!(
            error.to_string().ends_with("exists and holds no proof"),
            "{error}"
        );
        assert_eq!(names(&root), ["notes"]);
        assert!(Artifact::create(&root.join("..")).is_err());
    }

    #[test]
    fn failed_removal_is_error() {
        let file = root("file").join("staging");
        fs::write(&file, "").unwrap();
        assert!(remove(&file).is_err());
        assert!(file.exists());
    }
}
