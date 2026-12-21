//! What a proof is bound to: an exercise's manifest, assessment and references (ADR-0048)

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{AssessmentDigest, release::hash_file, solution::References};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentDigest(#[serde(with = "hex")] [u8; 32]);

pub(crate) fn content_digest(
    assessment: &AssessmentDigest,
    references: &References,
) -> ContentDigest {
    let mut hasher = Sha256::new();
    hasher.update(assessment.as_bytes());
    for (pack, files) in references {
        for file in files.iter() {
            let path = Path::new(pack.as_str()).join(file.path.as_str());
            hash_file(&mut hasher, &path, file.source.as_bytes());
        }
    }
    ContentDigest(hasher.finalize().into())
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use crate::{ContentDigest, fixtures::content_with_sum, validate};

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
    fn digest_ignores_location() {
        let here = content_with_sum("content-here");
        let there = content_with_sum("content-there");
        for content in [&here, &there] {
            fs::create_dir_all(content.join("activities")).unwrap();
        }
        assert_eq!(digest(&here), digest(&there));
    }
}
