//! An exercise's manifest, `exercise.toml` (ADR-0048)

use std::{fs, io, num::NonZeroU32, path::Path};

use contracts::Id;
use serde::{Deserialize, Deserializer, de::Error as _};

use crate::errors::{invalid, located};

pub const MANIFEST: &str = "exercise.toml";

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawManifest")]
pub struct Manifest {
    pub title: String,
    pub tags: Vec<Id>,
    pub family: Family,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Family {
    Code(Code),
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "RawCode")]
pub struct Code {
    pub compare: Compare,
    pub visible_cases: VisibleCases,
    /// Absent: the judge's own limit
    pub time_ms: Option<NonZeroU32>,
    pub memory_mib: Option<NonZeroU32>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Compare {
    #[default]
    Lines,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VisibleCases {
    #[default]
    Examples,
    Graded,
}

#[derive(Deserialize)]
#[expect(dead_code, reason = "its reserved names are only ever refused")]
#[serde(deny_unknown_fields)]
struct RawManifest {
    title: String,
    #[serde(default)]
    tags: Vec<Id>,
    code: Option<Code>,
    choice: Option<Unsupported>,
    numerical: Option<Unsupported>,
    math: Option<Unsupported>,
    essay: Option<Unsupported>,
}

impl TryFrom<RawManifest> for Manifest {
    type Error = &'static str;

    fn try_from(raw: RawManifest) -> Result<Self, Self::Error> {
        let code = raw.code.ok_or("no family table: expected `[code]`")?;
        Ok(Self {
            title: raw.title,
            tags: raw.tags,
            family: Family::Code(code),
        })
    }
}

#[derive(Deserialize)]
#[expect(dead_code, reason = "its reserved names are only ever refused")]
#[serde(deny_unknown_fields)]
struct RawCode {
    #[serde(default)]
    compare: Compare,
    #[serde(default)]
    visible_cases: VisibleCases,
    time_ms: Option<NonZeroU32>,
    memory_mib: Option<NonZeroU32>,
    languages: Option<Unsupported>,
    libraries: Option<Unsupported>,
    files: Option<Unsupported>,
    cpus: Option<Unsupported>,
    runs: Option<Unsupported>,
    network: Option<Unsupported>,
}

impl From<RawCode> for Code {
    fn from(raw: RawCode) -> Self {
        Self {
            compare: raw.compare,
            visible_cases: raw.visible_cases,
            time_ms: raw.time_ms,
            memory_mib: raw.memory_mib,
        }
    }
}

// A name reserved by ADR-0048: refused at its line as "not yet supported", never as unknown
enum Unsupported {}

impl<'de> Deserialize<'de> for Unsupported {
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(D::Error::custom("not yet supported"))
    }
}

pub fn read_manifest(exercise: &Path) -> io::Result<Manifest> {
    let file = exercise.join(MANIFEST);
    let text = fs::read_to_string(&file).map_err(|error| located(&file, error))?;
    toml::from_str(&text).map_err(|error| invalid(&file, &error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::temp_dir;
    use std::{assert_matches, path::PathBuf};

    const MINIMAL: &str = "title = \"Sum\"\n[code]\n";

    fn exercise_with(name: &str, manifest: &str) -> PathBuf {
        let dir = temp_dir(name);
        fs::write(dir.join(MANIFEST), manifest).unwrap();
        dir
    }

    #[track_caller]
    fn refusal(name: &str, manifest: &str) -> String {
        let error = read_manifest(&exercise_with(name, manifest)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        error.to_string()
    }

    #[test]
    fn minimal_takes_defaults() {
        let manifest = read_manifest(&exercise_with("manifest-minimal", MINIMAL)).unwrap();
        assert_eq!(
            manifest,
            Manifest {
                title: "Sum".to_owned(),
                tags: Vec::new(),
                family: Family::Code(Code {
                    compare: Compare::Lines,
                    visible_cases: VisibleCases::Examples,
                    time_ms: None,
                    memory_mib: None,
                }),
            }
        );
    }

    #[test]
    fn every_code_field_is_read() {
        let text = r#"
title = "Trace"
tags = ["arrays-2d", "loops"]

[code]
compare = "lines"
visible_cases = "graded"
time_ms = 1000
memory_mib = 256
"#;
        let manifest = read_manifest(&exercise_with("manifest-full", text)).unwrap();
        assert_eq!(
            manifest.tags,
            ["arrays-2d".parse().unwrap(), "loops".parse().unwrap()]
        );
        let Family::Code(code) = manifest.family;
        assert_eq!(code.visible_cases, VisibleCases::Graded);
        assert_eq!(code.time_ms, NonZeroU32::new(1000));
        assert_eq!(code.memory_mib, NonZeroU32::new(256));
    }

    #[test]
    fn missing_family_is_refused() {
        assert!(refusal("manifest-no-family", "title = \"Sum\"\n").contains("[code]"));
    }

    #[test]
    fn reserved_family_is_refused() {
        let message = refusal("manifest-choice", "title = \"Sum\"\n\n[choice]\n");
        assert!(message.contains("not yet supported"));
        assert!(message.contains("line 3"));
    }

    #[test]
    fn reserved_code_field_refused() {
        let message = refusal(
            "manifest-network",
            "title = \"Sum\"\n[code]\nnetwork = \"none\"\n",
        );
        assert!(message.contains("not yet supported"));
        assert!(message.contains("line 3"));
    }

    #[test]
    fn unknown_field_is_refused() {
        let message = refusal("manifest-unknown", "title = \"Sum\"\nlevel = 2\n[code]\n");
        assert!(message.contains("unknown field `level`"));
    }

    #[test]
    fn unknown_code_field_refused() {
        let message = refusal(
            "manifest-code-unknown",
            "title = \"Sum\"\n[code]\ntimeout = 1\n",
        );
        assert!(message.contains("unknown field `timeout`"));
    }

    #[test]
    fn invalid_tag_is_refused() {
        refusal(
            "manifest-tag",
            "title = \"Sum\"\ntags = [\"Loops\"]\n[code]\n",
        );
    }

    #[test]
    fn unknown_compare_is_refused() {
        refusal(
            "manifest-compare",
            "title = \"Sum\"\n[code]\ncompare = \"tokens\"\n",
        );
    }

    #[test]
    fn zero_limit_is_refused() {
        refusal("manifest-zero", "title = \"Sum\"\n[code]\ntime_ms = 0\n");
    }

    #[test]
    fn refusal_names_the_file() {
        let message = refusal("manifest-named", "title = \"Sum\"\n");
        assert!(message.contains(MANIFEST));
    }

    #[test]
    fn missing_manifest_not_found() {
        assert_matches!(
            read_manifest(&temp_dir("manifest-missing")),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
    }
}
