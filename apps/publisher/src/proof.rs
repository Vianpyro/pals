//! What `judge prove` saw pass, and what `publish` requires (ADR-0048)

use std::{collections::BTreeMap, fs, io, path::Path};

use contracts::Id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{ContentDigest, Failure, Validated, failure::all};

const UNPROVEN: &str = "no proof: run judge prove";
const CHANGED: &str = "changed since its proof: run judge prove";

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
pub struct Admitted(Validated);

impl Admitted {
    pub fn validated(&self) -> &Validated {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof(BTreeMap<Id, Proven>);

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proven {
    content: ContentDigest,
    packs: BTreeMap<Id, PackDigest>,
}

impl Proof {
    pub fn new(validated: &Validated, pack: impl Fn(&Id) -> PackDigest) -> Self {
        let exercises = validated.exercises().iter().map(|(id, exercise)| {
            let packs = exercise.references().keys();
            let proven = Proven {
                content: *exercise.digest(),
                packs: packs.map(|name| (name.clone(), pack(name))).collect(),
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

    pub fn admit(&self, validated: Validated) -> Result<Admitted, Failure> {
        let checks = validated
            .exercises
            .iter()
            .map(|(id, exercise)| match self.0.get(id) {
                Some(proven) if proven.content == *exercise.digest() => Ok(()),
                Some(_) => Err(Failure::invalid(exercise.dir(), CHANGED)),
                None => Err(Failure::invalid(exercise.dir(), UNPROVEN)),
            });
        all(checks)?;
        Ok(Admitted(validated))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use content::Diagnostic;
    use serde_json::json;

    use super::*;
    use crate::{
        fixtures::{assert_invalid, content_with_sum, temp_dir},
        validate,
    };

    fn sum(name: &str) -> PathBuf {
        let content = content_with_sum(name);
        fs::create_dir_all(content.join("activities")).unwrap();
        content
    }

    fn proof_of(content: &Path) -> Proof {
        Proof::new(&validate(content).unwrap(), |_| PackDigest::of(b"pack"))
    }

    fn proof(name: &str) -> Proof {
        proof_of(&sum(name))
    }

    fn refusal(proof: Proof, content: &Path) -> Diagnostic {
        let found = assert_invalid(proof.admit(validate(content).unwrap()));
        let [diagnostic] = found.as_slice() else {
            panic!("expected one diagnostic, got {found}");
        };
        diagnostic.clone()
    }

    #[test]
    fn proven_is_admitted() {
        let content = sum("proof-admitted");
        let admitted = proof_of(&content)
            .admit(validate(&content).unwrap())
            .unwrap();
        let exercises = admitted.validated().exercises().keys();
        assert_eq!(exercises.map(Id::as_str).collect::<Vec<_>>(), ["sum"]);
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
