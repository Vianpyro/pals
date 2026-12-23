//! The files of an exercise's code, and the one rule their paths follow (ADR-0041)

use std::{collections::HashSet, error::Error, fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, de};
use ts_rs::TS;

/// Cap on the total size of an item's sources
pub const MAX_SOURCE: usize = 1024 * 1024;
pub const MAX_FILES: usize = 64;
const MAX_DEPTH: usize = 8;
const MAX_PATH: usize = 255;

/// A relative path that cannot leave the submission's directory nor hide in it
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct FilePath(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidPath(String);

impl fmt::Display for InvalidPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid path {:?}", self.0)
    }
}

impl Error for InvalidPath {}

impl FilePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_segment(segment: &str) -> bool {
    let mut bytes = segment.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn is_path(value: &str) -> bool {
    value.len() <= MAX_PATH
        && value.split('/').count() <= MAX_DEPTH
        && value.split('/').all(is_segment)
}

impl TryFrom<String> for FilePath {
    type Error = InvalidPath;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_path(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidPath(value))
        }
    }
}

impl FromStr for FilePath {
    type Err = InvalidPath;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

impl<'de> Deserialize<'de> for FilePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .try_into()
            .map_err(de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct File {
    pub path: FilePath,
    pub source: String,
}

/// A set of files that can all be written to one directory, sorted by path
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Files(Vec<File>);

impl Files {
    pub fn iter(&self) -> impl Iterator<Item = &File> {
        self.0.iter()
    }

    /// Nothing to judge, since a submission must hold at least one non-empty file (ADR-0041)
    pub fn is_blank(&self) -> bool {
        self.0.iter().all(|file| file.source.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidFiles {
    Empty,
    TooMany,
    TooLarge,
    /// Two paths differ only by case, or one is a directory of the other
    Clash,
}

impl fmt::Display for InvalidFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "no file",
            Self::TooMany => "too many files",
            Self::TooLarge => "files too large",
            Self::Clash => "two paths clash",
        })
    }
}

impl Error for InvalidFiles {}

// Case-insensitive, since students' file systems often are
fn clash(files: &[File]) -> bool {
    let mut seen = HashSet::new();
    let lowered: Vec<String> = files
        .iter()
        .map(|file| file.path.as_str().to_ascii_lowercase())
        .collect();
    let duplicate = lowered.iter().any(|path| !seen.insert(path.as_str()));
    duplicate
        || lowered.iter().any(|path| {
            path.match_indices('/')
                .any(|(slash, _)| seen.contains(&path[..slash]))
        })
}

impl TryFrom<Vec<File>> for Files {
    type Error = InvalidFiles;

    fn try_from(mut files: Vec<File>) -> Result<Self, Self::Error> {
        if files.is_empty() {
            return Err(InvalidFiles::Empty);
        }
        if files.len() > MAX_FILES {
            return Err(InvalidFiles::TooMany);
        }
        if files.iter().map(|file| file.source.len()).sum::<usize>() > MAX_SOURCE {
            return Err(InvalidFiles::TooLarge);
        }
        if clash(&files) {
            return Err(InvalidFiles::Clash);
        }
        files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        Ok(Self(files))
    }
}

impl<'de> Deserialize<'de> for Files {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<File>::deserialize(deserializer)?
            .try_into()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(value: &str) -> FilePath {
        value.parse().unwrap()
    }

    fn file(name: &str, source: &str) -> File {
        File {
            path: path(name),
            source: source.to_string(),
        }
    }

    fn files(set: &[(&str, &str)]) -> Result<Files, InvalidFiles> {
        set.iter()
            .map(|(name, source)| file(name, source))
            .collect::<Vec<_>>()
            .try_into()
    }

    #[track_caller]
    fn assert_all_invalid(values: &[&str]) {
        for value in values {
            assert!(value.parse::<FilePath>().is_err(), "{value:?} was accepted");
        }
    }

    #[test]
    fn keeps_nested_path() {
        assert_eq!(path("shapes/Shape.java").as_str(), "shapes/Shape.java");
        assert_eq!(path("_x/a-b.c").as_str(), "_x/a-b.c");
    }

    #[test]
    fn json_path_is_checked() {
        let error = serde_json::from_str::<FilePath>(r#""../x""#).unwrap_err();
        assert!(error.to_string().contains("invalid path"), "{error}");
    }

    #[test]
    fn cannot_escape_the_root() {
        assert_all_invalid(&[".", "..", "../x", "a/../b", "/x", "/etc/passwd"]);
    }

    #[test]
    fn leading_dot_or_dash() {
        assert_all_invalid(&[".hidden", "a/.git/config", "-rf", "a/-b"]);
    }

    #[test]
    fn empty_segments_are_invalid() {
        assert_all_invalid(&["", "/", "a//b", "a/"]);
    }

    #[test]
    fn windows_paths_are_invalid() {
        assert_all_invalid(&[r"a\b", "C:/x", r"C:\x", r"\\server\share"]);
    }

    #[test]
    fn foreign_bytes_are_invalid() {
        assert_all_invalid(&["a b.c", "é.c", "a\0", "a\n", "a*.c"]);
    }

    #[test]
    fn depth_is_bounded() {
        let deepest = format!("{}x.c", "a/".repeat(MAX_DEPTH - 1));
        assert!(deepest.parse::<FilePath>().is_ok());
        assert_all_invalid(&[&format!("a/{deepest}")]);
    }

    #[test]
    fn length_is_bounded() {
        assert!("x".repeat(MAX_PATH).parse::<FilePath>().is_ok());
        assert_all_invalid(&[&"x".repeat(MAX_PATH + 1)]);
    }

    #[test]
    fn set_needs_one_file() {
        assert_eq!(files(&[]), Err(InvalidFiles::Empty));
    }

    #[test]
    fn order_does_not_matter() {
        assert_eq!(
            files(&[("b.c", "b"), ("a.c", "a")]),
            files(&[("a.c", "a"), ("b.c", "b")])
        );
    }

    #[test]
    fn case_only_twins_clash() {
        assert_eq!(files(&[("a.c", ""), ("a.c", "")]), Err(InvalidFiles::Clash));
        assert_eq!(
            files(&[("Main.java", ""), ("main.java", "")]),
            Err(InvalidFiles::Clash)
        );
    }

    #[test]
    fn file_is_not_a_directory() {
        assert_eq!(files(&[("a", ""), ("a/b.c", "")]), Err(InvalidFiles::Clash));
        assert_eq!(files(&[("A", ""), ("a/b.c", "")]), Err(InvalidFiles::Clash));
        assert!(files(&[("a.c", ""), ("a/b.c", "")]).is_ok());
    }

    #[test]
    fn total_is_bounded() {
        let half = "x".repeat(MAX_SOURCE / 2);
        assert!(files(&[("a.c", &half), ("b.c", &half)]).is_ok());
        let over = format!("{half}x");
        assert_eq!(
            files(&[("a.c", &half), ("b.c", &over)]),
            Err(InvalidFiles::TooLarge)
        );
    }

    #[test]
    fn count_is_bounded() {
        let names: Vec<String> = (0..=MAX_FILES).map(|n| format!("{n}.c")).collect();
        let set: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "")).collect();
        assert!(files(&set[..MAX_FILES]).is_ok());
        assert_eq!(files(&set), Err(InvalidFiles::TooMany));
    }

    #[test]
    fn blank_when_all_empty() {
        assert!(files(&[("a.c", ""), ("b.c", "")]).unwrap().is_blank());
        assert!(!files(&[("a.c", ""), ("b.c", "x")]).unwrap().is_blank());
    }

    #[test]
    fn json_set_is_checked() {
        let json = r#"[{"path": "a.c", "source": ""}, {"path": "A.c", "source": ""}]"#;
        let error = serde_json::from_str::<Files>(json).unwrap_err();
        assert!(error.to_string().contains("clash"), "{error}");
    }

    #[test]
    fn set_is_json_array() {
        let set = files(&[("main.py", "print(0)")]).unwrap();
        assert_eq!(
            serde_json::to_value(&set).unwrap(),
            serde_json::json!([{"path": "main.py", "source": "print(0)"}])
        );
    }

    #[test]
    fn iter_yields_every_file() {
        let set = files(&[("b.c", "b"), ("a.c", "a")]).unwrap();
        let paths: Vec<_> = set.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["a.c", "b.c"]);
    }
}
