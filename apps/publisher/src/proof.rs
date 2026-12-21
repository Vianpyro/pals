//! What `judge prove` saw pass, and what `publish` requires (ADR-0048)

use std::collections::BTreeMap;

use contracts::Id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{ContentDigest, Validated};

/// The digest of a pack's `pack.toml`, which pins its image by digest
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDigest(#[serde(with = "hex")] [u8; 32]);

impl PackDigest {
    pub fn of(pack_toml: &[u8]) -> Self {
        Self(Sha256::digest(pack_toml).into())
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
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;
    use crate::{fixtures::content_with_sum, validate};

    fn proof(name: &str) -> Proof {
        let content = content_with_sum(name);
        fs::create_dir_all(content.join("activities")).unwrap();
        Proof::new(&validate(&content).unwrap(), |_| PackDigest::of(b"pack"))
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
        let text = serde_json::to_string(&proof).unwrap();
        assert_eq!(serde_json::from_str::<Proof>(&text).unwrap(), proof);
    }
}
