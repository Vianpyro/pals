//! An exercise's manifest, `exercise.toml` (ADR-0048)

use std::{fs, path::Path, time::Duration};

use contracts::Id;
use serde::Deserialize;
use toml::Spanned;

use crate::{
    diagnostics::{Diagnostic, Diagnostics, Position},
    reserved::Unsupported,
    title::Title,
};

pub const MANIFEST: &str = "exercise.toml";

#[derive(Debug, PartialEq)]
pub struct Manifest {
    pub title: Title,
    pub tags: Vec<Tag>,
    pub family: Family,
}

/// A tag and its place in the manifest, since only the course tells whether it exists
#[derive(Debug, PartialEq)]
pub struct Tag {
    pub id: Id,
    pub at: Position,
}

#[derive(Debug, PartialEq)]
pub enum Family {
    Code(Code),
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(from = "RawCode")]
pub struct Code {
    pub compare: Compare,
    pub visible_cases: VisibleCases,
    pub time: TimeLimit,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize)]
#[serde(from = "RawCompare")]
pub enum Compare {
    #[default]
    Lines,
    Tokens,
    UnorderedLines,
    Real(Tolerance),
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum RawCompare {
    Lines,
    Tokens,
    UnorderedLines,
    Real(Tolerance),
    Checker(Unsupported),
}

impl From<RawCompare> for Compare {
    fn from(raw: RawCompare) -> Self {
        match raw {
            RawCompare::Lines => Self::Lines,
            RawCompare::Tokens => Self::Tokens,
            RawCompare::UnorderedLines => Self::UnorderedLines,
            RawCompare::Real(tolerance) => Self::Real(tolerance),
            RawCompare::Checker(never) => match never {},
        }
    }
}

/// How far a numeric token may be from the expected one, absolutely or relatively to it
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(try_from = "RawTolerance")]
pub struct Tolerance {
    absolute: f64,
    relative: f64,
}

impl Tolerance {
    pub fn holds(self, expected: f64, actual: f64) -> bool {
        let gap = (actual - expected).abs();
        gap <= self.absolute || gap <= self.relative * expected.abs()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTolerance {
    absolute: Option<f64>,
    relative: Option<f64>,
}

impl TryFrom<RawTolerance> for Tolerance {
    type Error = &'static str;

    fn try_from(raw: RawTolerance) -> Result<Self, Self::Error> {
        if raw.absolute.is_none() && raw.relative.is_none() {
            return Err("expected `absolute`, `relative` or both");
        }
        let bound = |tolerance: Option<f64>| match tolerance.unwrap_or(0.0) {
            tolerance if tolerance.is_finite() && tolerance >= 0.0 => Ok(tolerance),
            _ => Err("expected a finite tolerance of 0 or more"),
        };
        Ok(Self {
            absolute: bound(raw.absolute)?,
            relative: bound(raw.relative)?,
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VisibleCases {
    #[default]
    Examples,
    Graded,
}

/// How long each case or unit test may run
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "u64")]
pub struct TimeLimit(Duration);

impl TimeLimit {
    const MIN: Duration = Duration::from_secs(1);
    const MAX: Duration = Duration::from_secs(10);

    pub fn get(self) -> Duration {
        self.0
    }
}

impl Default for TimeLimit {
    fn default() -> Self {
        Self(Self::MAX)
    }
}

impl TryFrom<u64> for TimeLimit {
    type Error = &'static str;

    fn try_from(milliseconds: u64) -> Result<Self, Self::Error> {
        let time = Duration::from_millis(milliseconds);
        (Self::MIN..=Self::MAX)
            .contains(&time)
            .ok_or("expected 1000 to 10000 milliseconds")?;
        Ok(Self(time))
    }
}

#[derive(Deserialize)]
#[expect(dead_code, reason = "its reserved names are only ever refused")]
#[serde(deny_unknown_fields)]
struct RawManifest {
    title: Title,
    #[serde(default)]
    tags: Vec<Spanned<Id>>,
    locale: Option<Unsupported>,
    code: Option<Code>,
    choice: Option<Unsupported>,
    numerical: Option<Unsupported>,
    math: Option<Unsupported>,
    essay: Option<Unsupported>,
}

#[derive(Deserialize)]
#[expect(dead_code, reason = "its reserved names are only ever refused")]
#[serde(deny_unknown_fields)]
struct RawCode {
    #[serde(default)]
    compare: Compare,
    #[serde(default)]
    visible_cases: VisibleCases,
    #[serde(default, rename = "time_ms")]
    time: TimeLimit,
    memory_mib: Option<Unsupported>,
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
            time: raw.time,
        }
    }
}

pub fn read_manifest(exercise: &Path) -> Result<Manifest, Diagnostics> {
    let file = exercise.join(MANIFEST);
    let text =
        fs::read_to_string(&file).map_err(|error| Diagnostic::file(&file, error.to_string()))?;
    let raw: RawManifest =
        toml::from_str(&text).map_err(|error| Diagnostic::toml(&file, &text, &error))?;
    let code = raw
        .code
        .ok_or_else(|| Diagnostic::file(&file, "no family table: expected `[code]`"))?;
    let tags = raw.tags.into_iter().map(|tag| Tag {
        at: Position::of(&text, tag.span().start),
        id: tag.into_inner(),
    });
    Ok(Manifest {
        title: raw.title,
        tags: tags.collect(),
        family: Family::Code(code),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::temp_dir;
    use std::path::PathBuf;

    const MINIMAL: &str = "title = \"Sum\"\n[code]\n";

    fn exercise_with(name: &str, manifest: &str) -> PathBuf {
        let dir = temp_dir(name);
        fs::write(dir.join(MANIFEST), manifest).unwrap();
        dir
    }

    #[track_caller]
    fn refusal_of(exercise: &Path) -> Diagnostic {
        let diagnostics = read_manifest(exercise).unwrap_err();
        let [found] = diagnostics.as_slice() else {
            panic!("expected one refusal: {diagnostics:?}");
        };
        found.clone()
    }

    #[track_caller]
    fn refusal(name: &str, manifest: &str) -> Diagnostic {
        refusal_of(&exercise_with(name, manifest))
    }

    fn line(found: &Diagnostic) -> Option<usize> {
        found.at.map(|at| at.line.get())
    }

    #[test]
    fn minimal_takes_defaults() {
        let manifest = read_manifest(&exercise_with("manifest-minimal", MINIMAL)).unwrap();
        assert_eq!(
            manifest,
            Manifest {
                title: Title::try_from("Sum".to_owned()).unwrap(),
                tags: Vec::new(),
                family: Family::Code(Code {
                    compare: Compare::Lines,
                    visible_cases: VisibleCases::Examples,
                    time: TimeLimit::default(),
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
"#;
        let manifest = read_manifest(&exercise_with("manifest-full", text)).unwrap();
        let tags = manifest.tags.iter().map(|tag| {
            let Position { line, column } = tag.at;
            (tag.id.as_str(), line.get(), column.get())
        });
        assert_eq!(
            tags.collect::<Vec<_>>(),
            [("arrays-2d", 3, 9), ("loops", 3, 22)]
        );
        let Family::Code(code) = manifest.family;
        assert_eq!(code.visible_cases, VisibleCases::Graded);
    }

    #[test]
    fn missing_family_is_refused() {
        let found = refusal("manifest-no-family", "title = \"Sum\"\n");
        assert!(found.message.contains("[code]"));
    }

    #[test]
    fn reserved_family_is_refused() {
        let found = refusal("manifest-choice", "title = \"Sum\"\n\n[choice]\n");
        assert!(found.message.contains("not yet supported"));
        assert_eq!(line(&found), Some(3));
    }

    #[test]
    fn reserved_code_field_refused() {
        let found = refusal(
            "manifest-network",
            "title = \"Sum\"\n[code]\nnetwork = \"none\"\n",
        );
        assert!(found.message.contains("not yet supported"));
        assert_eq!(line(&found), Some(3));
    }

    #[test]
    fn locale_not_yet_supported() {
        let text = "title = \"Sum\"\nlocale = \"en\"\n[code]\n";
        let found = refusal("manifest-locale", text);
        assert!(found.message.contains("not yet supported"), "{found:?}");
        assert_eq!(line(&found), Some(2));
    }

    #[test]
    fn unknown_field_is_refused() {
        let found = refusal("manifest-unknown", "title = \"Sum\"\nlevel = 2\n[code]\n");
        assert!(found.message.contains("unknown field `level`"));
        assert_eq!(line(&found), Some(2));
    }

    #[test]
    fn unknown_code_field_refused() {
        let found = refusal(
            "manifest-code-unknown",
            "title = \"Sum\"\n[code]\ntimeout = 1\n",
        );
        assert!(found.message.contains("unknown field `timeout`"));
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
            "title = \"Sum\"\n[code]\ncompare = \"fuzzy\"\n",
        );
    }

    fn compare(name: &str, compare: &str) -> Compare {
        let text = format!("title = \"Sum\"\n[code]\ncompare = {compare}\n");
        let Family::Code(code) = read_manifest(&exercise_with(name, &text)).unwrap().family;
        code.compare
    }

    #[test]
    fn catalog_compares_are_read() {
        assert_eq!(compare("compare-tokens", "\"tokens\""), Compare::Tokens);
        let unordered = compare("compare-unordered", "\"unordered-lines\"");
        assert_eq!(unordered, Compare::UnorderedLines);
    }

    #[test]
    fn real_takes_one_tolerance() {
        let Compare::Real(tolerance) = compare("compare-real", "{ real = { absolute = 1e-6 } }")
        else {
            panic!("expected a real comparison");
        };
        assert!(tolerance.holds(1.0, 1.0000005));
        assert!(!tolerance.holds(1e9, 1e9 + 1.0));
    }

    #[test]
    fn relative_scales_with_expected() {
        let Compare::Real(tolerance) =
            compare("compare-relative", "{ real = { relative = 1e-9 } }")
        else {
            panic!("expected a real comparison");
        };
        assert!(tolerance.holds(1e9, 1e9 + 0.5));
        assert!(!tolerance.holds(0.0, 1e-12));
    }

    #[test]
    fn real_needs_a_tolerance() {
        let text = "title = \"Sum\"\n[code]\ncompare = { real = {} }\n";
        let found = refusal("compare-no-tolerance", text);
        assert!(
            found.message.contains("`absolute`, `relative` or both"),
            "{found:?}"
        );
        assert_eq!(line(&found), Some(3));
    }

    #[test]
    fn negative_tolerance_refused() {
        for tolerance in ["absolute = -1e-6", "relative = nan", "absolute = inf"] {
            let text =
                format!("title = \"Sum\"\n[code]\ncompare = {{ real = {{ {tolerance} }} }}\n");
            let found = refusal("compare-negative", &text);
            assert!(
                found.message.contains("finite tolerance of 0 or more"),
                "{tolerance}"
            );
        }
    }

    #[test]
    fn unknown_tolerance_refused() {
        let text = "title = \"Sum\"\n[code]\ncompare = { real = { ulps = 4 } }\n";
        let found = refusal("compare-ulps", text);
        assert!(found.message.contains("unknown field `ulps`"), "{found:?}");
    }

    #[test]
    fn checker_not_yet_supported() {
        let text = "title = \"Sum\"\n[code]\ncompare = { checker = \"graph\" }\n";
        let found = refusal("compare-checker", text);
        assert!(found.message.contains("not yet supported"), "{found:?}");
        assert_eq!(line(&found), Some(3));
    }
    #[test]
    fn time_limit_has_bounds() {
        for time in ["1000", "10000"] {
            let text = format!("title = \"Sum\"\n[code]\ntime_ms = {time}\n");
            let manifest = read_manifest(&exercise_with("manifest-time", &text)).unwrap();
            let Family::Code(code) = manifest.family;
            assert_eq!(code.time.get().as_millis().to_string(), time);
        }
        for time in ["-1", "0", "999", "10001"] {
            let text = format!("title = \"Sum\"\n[code]\ntime_ms = {time}\n");
            assert_eq!(line(&refusal("manifest-no-time", &text)), Some(3), "{time}");
        }
    }

    #[test]
    fn memory_not_yet_supported() {
        let text = "title = \"Sum\"\n[code]\nmemory_mib = 256\n";
        let found = refusal("manifest-memory", text);
        assert!(found.message.contains("not yet supported"));
        assert_eq!(line(&found), Some(3));
    }

    #[test]
    fn blank_title_is_refused() {
        let found = refusal("manifest-blank-title", "title = \" \"\n[code]\n");
        assert_eq!(line(&found), Some(1));
    }

    #[test]
    fn refusal_names_the_file() {
        let found = refusal("manifest-named", "title = \"Sum\"\n");
        assert!(found.file.ends_with(MANIFEST));
    }

    #[test]
    fn missing_manifest_refused() {
        let found = refusal_of(&temp_dir("manifest-missing"));
        assert!(found.file.ends_with(MANIFEST));
        assert_eq!(found.at, None);
    }
}
