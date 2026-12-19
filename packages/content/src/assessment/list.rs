//! One visibility's `cases.toml` and the data files beside it, checked both ways (ADR-0048)

use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    fs, io,
    num::NonZeroU32,
    ops::Range,
    path::{Path, PathBuf},
};

use contracts::Id;
use serde::Deserialize;
use toml::Spanned;

use super::MAX_CASE_FILE;
use crate::{diagnostics::Diagnostic, reserved::Unsupported, title::Title};

const LIST: &str = "cases.toml";

pub(super) struct CaseList {
    file: PathBuf,
    text: String,
    pub(super) cases: Vec<Listed>,
    pub(super) groups: Vec<RawGroup>,
}

pub(super) struct Listed {
    pub(super) declared: RawCase,
    pub(super) input: Vec<u8>,
    pub(super) expected: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawList {
    #[serde(default, rename = "case")]
    cases: Vec<RawCase>,
    #[serde(default, rename = "group")]
    groups: Vec<RawGroup>,
}

#[derive(Deserialize)]
#[expect(dead_code, reason = "its reserved names are only ever refused")]
#[serde(deny_unknown_fields)]
pub(super) struct RawCase {
    pub(super) name: Spanned<Id>,
    pub(super) title: Option<Spanned<Title>>,
    pub(super) validates: Option<Spanned<Id>>,
    pub(super) weight: Option<Spanned<NonZeroU32>>,
    pub(super) group: Option<Spanned<Id>>,
    generate: Option<Unsupported>,
    interactor: Option<Unsupported>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawGroup {
    pub(super) name: Spanned<Id>,
    #[serde(default = "one")]
    pub(super) weight: NonZeroU32,
}

fn one() -> NonZeroU32 {
    NonZeroU32::MIN
}

impl CaseList {
    /// Empty when `dir` does not exist
    pub(super) fn read(dir: &Path, found: &mut Vec<Diagnostic>) -> Self {
        let mut list = Self {
            file: dir.join(LIST),
            text: String::new(),
            cases: Vec::new(),
            groups: Vec::new(),
        };
        if !exists(dir, found) {
            return list;
        }
        let Some(raw) = list.parse(found) else {
            return list;
        };
        if raw.cases.is_empty() {
            found.push(Diagnostic::file(&list.file, "declares no case"));
        }
        undeclared(dir, &data_files(&raw.cases), found);
        list.groups = raw.groups;
        list.cases = raw
            .cases
            .into_iter()
            .filter_map(|declared| list.data(dir, declared, found))
            .collect();
        list
    }

    pub(super) fn at(&self, span: Range<usize>, message: impl Into<String>) -> Diagnostic {
        Diagnostic::spanned(&self.file, &self.text, span, message)
    }

    fn parse(&mut self, found: &mut Vec<Diagnostic>) -> Option<RawList> {
        let text = match read_file(&self.file).map(String::from_utf8) {
            Ok(Ok(text)) => text,
            Ok(Err(_)) => {
                found.push(Diagnostic::file(&self.file, "not UTF-8"));
                return None;
            }
            Err(error) => {
                found.push(Diagnostic::file(&self.file, error.to_string()));
                return None;
            }
        };
        self.text = text;
        toml::from_str(&self.text)
            .map_err(|error| found.push(Diagnostic::toml(&self.file, &self.text, &error)))
            .ok()
    }

    fn data(&self, dir: &Path, declared: RawCase, found: &mut Vec<Diagnostic>) -> Option<Listed> {
        let name = declared.name.get_ref().as_str();
        let mut read = |extension: &str| {
            let file = format!("{name}.{extension}");
            read_file(&dir.join(&file))
                .map_err(|error| {
                    found.push(self.at(declared.name.span(), format!("{file}: {error}")))
                })
                .ok()
        };
        let input = read("in");
        let expected = read("out");
        Some(Listed {
            input: input?,
            expected: expected?,
            declared,
        })
    }
}

fn exists(dir: &Path, found: &mut Vec<Diagnostic>) -> bool {
    match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() => true,
        Ok(_) => {
            found.push(Diagnostic::file(dir, "expected a directory"));
            false
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => {
            found.push(Diagnostic::file(dir, error.to_string()));
            false
        }
    }
}

fn data_files(cases: &[RawCase]) -> BTreeSet<OsString> {
    let data = cases.iter().flat_map(|case| {
        let name = case.name.get_ref().as_str();
        [format!("{name}.in"), format!("{name}.out")]
    });
    data.chain([LIST.to_owned()]).map(OsString::from).collect()
}

fn names(dir: &Path) -> io::Result<BTreeSet<OsString>> {
    fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect()
}

fn undeclared(dir: &Path, declared: &BTreeSet<OsString>, found: &mut Vec<Diagnostic>) {
    match names(dir) {
        Ok(names) => {
            for name in names.difference(declared) {
                found.push(Diagnostic::file(&dir.join(name), refusal(name)));
            }
        }
        Err(error) => found.push(Diagnostic::file(dir, error.to_string())),
    }
}

fn refusal(name: &OsStr) -> &'static str {
    let translation = name
        .to_str()
        .is_some_and(|name| name.starts_with("cases.") && name.ends_with(".toml"));
    if translation {
        "a translation: not yet supported"
    } else {
        "not declared in `cases.toml`"
    }
}

/// Data beside `visible/` and `hidden/` would never run
pub(super) fn misplaced(assessment: &Path, found: &mut Vec<Diagnostic>) {
    match names(assessment) {
        Ok(names) => {
            for name in names.iter().filter(|name| is_data(name)) {
                found.push(Diagnostic::file(
                    &assessment.join(name),
                    "belongs in `visible/` or `hidden/`",
                ));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => found.push(Diagnostic::file(assessment, error.to_string())),
    }
}

fn is_data(name: &OsStr) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension == "in" || extension == "out")
}

// Untrusted content, so no symlink and a bounded size
fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    (metadata.is_file() && metadata.len() <= MAX_CASE_FILE).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("not a regular file of at most {MAX_CASE_FILE} bytes"),
        )
    })?;
    fs::read(path)
}
