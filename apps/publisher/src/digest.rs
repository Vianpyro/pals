//! What a proof is bound to: an exercise's manifest, assessment, references and generators (ADR-0048)

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use content::assessment::Data;
use contracts::Files;

use crate::{AssessmentDigest, Generator, Generators, References, release::hash_file};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentDigest(#[serde(with = "hex")] [u8; 32]);

pub(crate) fn content_digest(
    assessment: &AssessmentDigest,
    references: &References,
    generators: &Generators,
) -> ContentDigest {
    let mut hasher = Sha256::new();
    hasher.update(assessment.as_bytes());
    for (pack, files) in references {
        hash_program(&mut hasher, Path::new(pack.as_str()), files);
    }
    for (name, Generator { pack, files }) in generators {
        // Relative to `solution/`, so no reference has the same path
        let dir = Path::new("../generators").join(name.as_str());
        hash_program(&mut hasher, &dir.join(pack.as_str()), files);
    }
    ContentDigest(hasher.finalize().into())
}

/// The digest of a generated case's input and expected output
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataDigest(#[serde(with = "hex")] [u8; 32]);

impl DataDigest {
    pub fn of(data: &Data) -> Self {
        let mut hasher = Sha256::new();
        hash_file(&mut hasher, Path::new("in"), &data.input);
        hash_file(&mut hasher, Path::new("out"), &data.expected);
        Self(hasher.finalize().into())
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

fn hash_program(hasher: &mut Sha256, dir: &Path, files: &Files) {
    for file in files.iter() {
        hash_file(
            hasher,
            &dir.join(file.path.as_str()),
            file.source.as_bytes(),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;
    use crate::{fixtures::content_with_sum, validate};

    fn digest(content: &Path) -> ContentDigest {
        let validated = validate(content).unwrap();
        *validated.exercises()[&"sum".parse().unwrap()].digest()
    }

    fn changed(name: &str, change: impl FnOnce(&Path)) -> bool {
        let content = content_with_sum(name);
        fs::create_dir_all(content.join("activities")).unwrap();
        let before = digest(&content);
        change(&content.join("exercises/sum"));
        before != digest(&content)
    }

    #[test]
    fn reference_changes_digest() {
        assert!(changed("content-reference", |sum| {
            fs::write(sum.join("solution/python/main.py"), "print(1 + 2)\n").unwrap();
        }));
    }

    #[test]
    fn renamed_pack_changes_digest() {
        assert!(changed("content-pack", |sum| {
            fs::rename(sum.join("solution/python"), sum.join("solution/pypy")).unwrap();
        }));
    }

    #[test]
    fn output_changes_digest() {
        assert!(changed("content-output", |sum| {
            fs::write(sum.join("assessment/hidden/big.out"), "4").unwrap();
        }));
    }

    #[test]
    fn generator_changes_digest() {
        let content = content_with_sum("content-generator");
        fs::create_dir_all(content.join("activities")).unwrap();
        let sum = content.join("exercises/sum");
        let list = "[[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n";
        fs::remove_dir_all(sum.join("assessment/hidden")).unwrap();
        fs::create_dir_all(sum.join("assessment/hidden")).unwrap();
        fs::write(sum.join("assessment/hidden/cases.toml"), list).unwrap();
        fs::create_dir_all(sum.join("generators/big/python")).unwrap();
        let program = sum.join("generators/big/python/main.py");
        fs::write(&program, "print(1)\n").unwrap();
        let before = digest(&content);
        fs::write(&program, "print(2)\n").unwrap();
        assert_ne!(before, digest(&content));
    }

    #[test]
    fn data_digest_covers_both() {
        let digest = |input: &str, expected: &str| {
            DataDigest::of(&Data {
                input: input.into(),
                expected: expected.into(),
            })
        };
        assert_eq!(digest("12", "3"), digest("12", "3"));
        assert_ne!(digest("12", "3"), digest("1", "23"));
        assert_ne!(digest("12", "3"), digest("3", "12"));
    }

    #[test]
    fn digest_ignores_location() {
        let here = content_with_sum("content-here");
        let there = content_with_sum("content-there");
        for content in [&here, &there] {
            fs::create_dir_all(content.join("activities")).unwrap();
        }
        assert_eq!(digest(&here), digest(&there));
    }
}
