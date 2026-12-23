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

use super::{Args, Data, MAX_CASE_FILE, Recipe, Source};
use crate::{diagnostics::Diagnostic, reserved::Unsupported, title::Title};

const LIST: &str = "cases.toml";

pub(super) struct CaseList<E> {
    file: PathBuf,
    text: String,
    pub(super) cases: Vec<Listed<E>>,
    pub(super) groups: Vec<RawGroup>,
}

pub(super) struct Listed<E> {
    pub(super) declared: RawCase,
    pub(super) source: Source<E>,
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
    pub(super) generate: Option<RawRecipe>,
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

impl CaseList<Option<Vec<u8>>> {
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
        undeclared(dir, &raw.cases, found);
        list.groups = raw.groups;
        list.cases = raw
            .cases
            .into_iter()
            .filter_map(|declared| list.data(dir, declared, found))
            .collect();
        list
    }

    pub(super) fn written(self, found: &mut Vec<Diagnostic>) -> CaseList<Vec<u8>> {
        let mut cases = Vec::new();
        for listed in self.cases {
            let source = match listed.source {
                Source::Generated(recipe) => Source::Generated(recipe),
                Source::Written(Data {
                    input,
                    expected: Some(expected),
                }) => Source::Written(Data { input, expected }),
                Source::Written(Data { expected: None, .. }) => {
                    let name = &listed.declared.name;
                    let message = format!(
                        "{}.out: unwritten, which `judge prove --fix` writes from the reference",
                        name.get_ref().as_str()
                    );
                    found.push(Diagnostic::spanned(
                        &self.file,
                        &self.text,
                        name.span(),
                        message,
                    ));
                    continue;
                }
            };
            cases.push(Listed {
                declared: listed.declared,
                source,
            });
        }
        CaseList {
            file: self.file,
            text: self.text,
            cases,
            groups: self.groups,
        }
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

    fn data(
        &self,
        dir: &Path,
        declared: RawCase,
        found: &mut Vec<Diagnostic>,
    ) -> Option<Listed<Option<Vec<u8>>>> {
        if let Some(raw) = &declared.generate {
            let source = Source::Generated(raw.recipe());
            return Some(Listed { declared, source });
        }
        let name = declared.name.get_ref().as_str();
        let read = |extension: &str| {
            let file = format!("{name}.{extension}");
            read_file(&dir.join(&file)).map_err(|error| (file, error))
        };
        let input = read("in");
        let expected = match read("out") {
            Ok(bytes) => Ok(Some(bytes)),
            // Unwritten: `read_to_fix` keeps the case, publication refuses it
            Err((_, error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(failure) => Err(failure),
        };
        let mut refuse = |(file, error): (String, io::Error)| {
            found.push(self.at(declared.name.span(), format!("{file}: {error}")));
        };
        let input = input.map_err(&mut refuse).ok();
        let expected = expected.map_err(&mut refuse).ok();
        Some(Listed {
            source: Source::Written(Data {
                input: input?,
                expected: expected?,
            }),
            declared,
        })
    }
}

impl<E> CaseList<E> {
    pub(super) fn at(&self, span: Range<usize>, message: impl Into<String>) -> Diagnostic {
        Diagnostic::spanned(&self.file, &self.text, span, message)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawRecipe {
    pub(super) by: Spanned<Id>,
    #[serde(default)]
    args: Args,
    seed: u64,
}

impl RawRecipe {
    fn recipe(&self) -> Recipe {
        Recipe {
            by: self.by.get_ref().clone(),
            args: self.args.clone(),
            seed: self.seed,
        }
    }
}

impl RawCase {
    fn data_files(&self) -> [OsString; 2] {
        let name = self.name.get_ref().as_str();
        [format!("{name}.in"), format!("{name}.out")].map(OsString::from)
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

fn names(dir: &Path) -> io::Result<BTreeSet<OsString>> {
    fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect()
}

fn undeclared(dir: &Path, cases: &[RawCase], found: &mut Vec<Diagnostic>) {
    let (generated, written): (Vec<_>, Vec<_>) =
        cases.iter().partition(|case| case.generate.is_some());
    let files = |cases: Vec<&RawCase>| -> BTreeSet<OsString> {
        cases.into_iter().flat_map(RawCase::data_files).collect()
    };
    let (generated, written) = (files(generated), files(written));
    match names(dir) {
        Ok(names) => {
            for name in names.difference(&written).filter(|name| *name != LIST) {
                let message = if generated.contains(name) {
                    "its case is generated, so it has no data file"
                } else {
                    refusal(name)
                };
                found.push(Diagnostic::file(&dir.join(name), message));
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
pub(super) fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    (metadata.is_file() && metadata.len() <= MAX_CASE_FILE).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("not a regular file of at most {MAX_CASE_FILE} bytes"),
        )
    })?;
    fs::read(path)
}
