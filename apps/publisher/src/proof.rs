//! What `judge prove` saw pass, and what `publish` requires (ADR-0048)

use std::{collections::BTreeMap, fs, io, path::Path};

use content::assessment::Generated;
use contracts::Id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    ContentDigest, DataDigest, Exercise, Failure, Projection, Validated, exercise_files,
    failure::all,
};

const UNPROVEN: &str = "no proof: run judge prove";
pub(crate) const CHANGED: &str = "changed since its proof: run judge prove";

/// The digest of a pack's `pack.toml`, which pins its image by digest
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDigest(#[serde(with = "hex")] [u8; 32]);

impl PackDigest {
    pub fn of(pack_toml: &[u8]) -> Self {
        Self(Sha256::digest(pack_toml).into())
    }
}

/// Validated content whose every exercise passed as it is now: only a proof admits it
#[derive(Debug)]
pub struct Admitted {
    pub(crate) exercises: BTreeMap<Id, Exercise>,
    pub(crate) projection: Projection,
    pub(crate) generated: GeneratedDigests,
}

/// The digests of each exercise's generated cases, by name
pub type GeneratedDigests = BTreeMap<Id, BTreeMap<Id, DataDigest>>;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof(BTreeMap<Id, Proven>);

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proven {
    content: ContentDigest,
    packs: BTreeMap<Id, PackDigest>,
    generated: BTreeMap<Id, DataDigest>,
}

impl Proof {
    pub fn new(
        validated: &Validated,
        pack: impl Fn(&Id) -> PackDigest,
        mut generated: GeneratedDigests,
    ) -> Self {
        let exercises = validated.exercises().iter().map(|(id, exercise)| {
            let packs = exercise.references().keys();
            let proven = Proven {
                content: *exercise.digest(),
                packs: packs.map(|name| (name.clone(), pack(name))).collect(),
                generated: generated.remove(id).unwrap_or_default(),
            };
            (id.clone(), proven)
        });
        Self(exercises.collect())
    }

    pub fn read(file: &Path) -> Result<Self, Failure> {
        let bytes = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(Failure::invalid(file, UNPROVEN));
            }
            Err(error) => return Err(error.into()),
        };
        serde_json::from_slice(&bytes)
            .map_err(|error| Failure::invalid(file, format!("not a proof: {error}")))
    }

    /// `visible` holds the generated data of the visible cases, the only ones a release shows
    pub fn admit(self, validated: Validated, visible: &Generated) -> Result<Admitted, Failure> {
        let files = all(validated.exercises.iter().map(|(id, exercise)| {
            let proven = self.proven(id, exercise)?;
            let cases = exercise.visible.iter();
            let cases = all(cases.map(|case| case.published(id, &proven.generated, visible)))?;
            Ok(exercise_files(&validated.content, exercise, &cases)?)
        }))?;
        let mut projection = validated.activities;
        projection.extend(files.into_iter().flatten());
        let generated = self
            .0
            .into_iter()
            .map(|(id, proven)| (id, proven.generated));
        Ok(Admitted {
            exercises: validated.exercises,
            projection,
            generated: generated.collect(),
        })
    }

    fn proven(&self, id: &Id, exercise: &Exercise) -> Result<&Proven, Failure> {
        match self.0.get(id) {
            Some(proven) if proven.content == *exercise.digest() => Ok(proven),
            Some(_) => Err(Failure::invalid(exercise.dir(), CHANGED)),
            None => Err(Failure::invalid(exercise.dir(), UNPROVEN)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use content::{Diagnostic, assessment::Data};
    use serde_json::json;

    use super::*;
    use crate::{
        fixtures::{assert_invalid, content_with_generated, content_with_sum, temp_dir},
        validate,
    };

    fn nothing() -> Generated {
        Generated::at(Path::new("nothing-generated"))
    }

    fn sum(name: &str) -> PathBuf {
        let content = content_with_sum(name);
        fs::create_dir_all(content.join("activities")).unwrap();
        content
    }

    fn with_data(content: &Path, generated: GeneratedDigests) -> Proof {
        let validated = validate(content).unwrap();
        Proof::new(&validated, |_| PackDigest::of(b"pack"), generated)
    }

    fn id(name: &str) -> Id {
        name.parse().unwrap()
    }

    // The visible data of `large` in this directory, and a proof of these ones
    fn generated(name: &str, input: &[u8], proven: &[u8]) -> (PathBuf, Generated, Proof) {
        let content = content_with_generated(name);
        let visible = Generated::at(&content.join("visible"));
        let [input_file, expected_file] = visible.files(&id("sum"), &id("large"));
        fs::create_dir_all(input_file.parent().unwrap()).unwrap();
        fs::write(&input_file, input).unwrap();
        fs::write(expected_file, "3").unwrap();
        let digest = DataDigest::of(&Data {
            input: proven.to_vec(),
            expected: b"3".to_vec(),
        });
        let digests = BTreeMap::from([(id("sum"), BTreeMap::from([(id("large"), digest)]))]);
        let proof = with_data(&content, digests);
        (content, visible, proof)
    }

    fn proof_of(content: &Path) -> Proof {
        with_data(content, BTreeMap::new())
    }

    fn proof(name: &str) -> Proof {
        proof_of(&sum(name))
    }

    fn refusal(proof: Proof, content: &Path) -> Diagnostic {
        let found = assert_invalid(proof.admit(validate(content).unwrap(), &nothing()));
        let [diagnostic] = found.as_slice() else {
            panic!("expected one diagnostic, got {found}");
        };
        diagnostic.clone()
    }

    #[test]
    fn proven_is_admitted() {
        let content = sum("proof-admitted");
        let admitted = proof_of(&content)
            .admit(validate(&content).unwrap(), &nothing())
            .unwrap();
        let exercises = admitted.exercises.keys();
        assert_eq!(exercises.map(Id::as_str).collect::<Vec<_>>(), ["sum"]);
    }

    #[test]
    fn proven_data_is_published() {
        let (content, visible, proof) = generated("proof-data", b"1 2", b"1 2");
        let validated = validate(&content).unwrap();
        let admitted = proof.admit(validated, &visible).unwrap();
        assert_eq!(
            admitted.projection[Path::new("exercises/sum/cases.json")],
            br#"[{"title":"Grand","input":"1 2","expected":"3"}]"#
        );
    }

    #[test]
    fn unproven_data_is_refused() {
        let (content, visible, proof) = generated("proof-data-changed", b"1 2", b"1 1");
        let [input, _] = visible.files(&id("sum"), &id("large"));
        for proof in [proof, with_data(&content, BTreeMap::new())] {
            let found = assert_invalid(proof.admit(validate(&content).unwrap(), &visible));
            assert_eq!(found.as_slice()[0].file, input);
            assert_eq!(found.as_slice()[0].message, CHANGED);
        }
    }

    #[test]
    fn binary_data_is_refused() {
        let (content, visible, proof) = generated("proof-data-binary", b"\xff", b"\xff");
        let found = assert_invalid(proof.admit(validate(&content).unwrap(), &visible));
        assert_eq!(found.as_slice()[0].message, "not UTF-8");
    }

    #[test]
    fn missing_data_is_io() {
        let (content, _, proof) = generated("proof-data-missing", b"1 2", b"1 2");
        let elsewhere = Generated::at(&content.join("elsewhere"));
        let result = proof.admit(validate(&content).unwrap(), &elsewhere);
        assert!(matches!(result, Err(Failure::Io(_))));
    }

    #[test]
    fn unproven_is_refused() {
        let content = sum("proof-unproven");
        let refused = refusal(Proof(BTreeMap::new()), &content);
        assert_eq!(refused.file, content.join("exercises/sum"));
        assert_eq!(refused.message, "no proof: run judge prove");
    }

    #[test]
    fn changed_is_refused() {
        let content = sum("proof-changed");
        let proof = proof_of(&content);
        fs::write(content.join("exercises/sum/assessment/hidden/big.out"), "4").unwrap();
        let refused = refusal(proof, &content);
        assert_eq!(refused.file, content.join("exercises/sum"));
        assert_eq!(refused.message, "changed since its proof: run judge prove");
    }

    #[test]
    fn missing_proof_is_named() {
        let file = temp_dir("proof-missing").join("proof.json");
        let found = assert_invalid(Proof::read(&file));
        assert_eq!(found.as_slice()[0].file, file);
        assert_eq!(found.as_slice()[0].message, "no proof: run judge prove");
    }

    #[test]
    fn malformed_proof_is_named() {
        let file = temp_dir("proof-malformed").join("proof.json");
        fs::write(&file, "{\"sum\": 1}").unwrap();
        let found = assert_invalid(Proof::read(&file));
        assert_eq!(found.as_slice()[0].file, file);
        assert!(found.as_slice()[0].message.starts_with("not a proof: "));
    }

    #[test]
    fn proof_names_each_pack() {
        let json = serde_json::to_value(proof("proof-packs")).unwrap();
        let pack = hex::encode(Sha256::digest(b"pack"));
        assert_eq!(json["sum"]["packs"], json!({ "python": pack }));
        assert_eq!(json["sum"]["content"].as_str().unwrap().len(), 64);
    }

    #[test]
    fn proof_reads_back() {
        let proof = proof("proof-back");
        let file = temp_dir("proof-back-file").join("proof.json");
        fs::write(&file, serde_json::to_vec(&proof).unwrap()).unwrap();
        assert_eq!(Proof::read(&file).unwrap(), proof);
    }

    #[test]
    fn unreadable_proof_is_io() {
        let dir = temp_dir("proof-dir");
        assert!(matches!(Proof::read(&dir), Err(Failure::Io(_))));
    }
}
