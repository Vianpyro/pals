//! The references of validated content, each planned as a student's work in its pack (ADR-0048)

use std::{collections::HashMap, time::Duration};

use content::{
    Diagnostic, Diagnostics, Family, Suites, Visibility,
    assessment::{Assessment, Case, read_assessment},
};
use contracts::{Files, Id};
use publisher::{Exercise, Failure, Validated};

use crate::{Pack, Runs, Unjudgeable};

#[derive(Debug)]
pub struct Proving<'a> {
    pub id: &'a Id,
    pub exercise: &'a Exercise,
    /// Half the time limit, so a correct student solution of the same speed keeps a margin
    pub time: Duration,
    /// Empty when every reference runs unit tests
    pub cases: Vec<(Visibility, Case)>,
    pub references: Vec<Reference<'a>>,
}

#[derive(Debug)]
pub struct Reference<'a> {
    pub name: &'a Id,
    pub pack: &'a Pack,
    pub files: &'a Files,
    pub runs: Runs<&'a Suites>,
}

pub fn plan<'a>(
    validated: &'a Validated,
    packs: &'a HashMap<Id, Pack>,
) -> Result<Vec<Proving<'a>>, Failure> {
    let mut found = Vec::new();
    let mut plan = Vec::new();
    for (id, exercise) in validated.exercises() {
        let choice = exercise.dir().join("assessment/choice.toml");
        if choice.try_exists()? {
            found.push(Diagnostic::file(&choice, "a choice item cannot be proven"));
        } else {
            plan.push(proving(id, exercise, packs, &mut found));
        }
    }
    Diagnostics::check(found)?;
    Ok(plan)
}

fn proving<'a>(
    id: &'a Id,
    exercise: &'a Exercise,
    packs: &'a HashMap<Id, Pack>,
    found: &mut Vec<Diagnostic>,
) -> Proving<'a> {
    let Family::Code(code) = &exercise.manifest().family;
    let references: Vec<_> = exercise
        .references()
        .iter()
        .filter_map(|(name, files)| reference(exercise, name, files, packs, found))
        .collect();
    let stdio = references
        .iter()
        .any(|reference| matches!(reference.runs, Runs::Cases));
    let cases = if stdio {
        read_assessment(exercise.dir(), code.visible_cases)
            .map(Assessment::into_cases)
            .unwrap_or_else(|diagnostics| {
                found.extend(diagnostics);
                Vec::new()
            })
    } else {
        Vec::new()
    };
    Proving {
        id,
        exercise,
        time: code.time.get() / 2,
        cases,
        references,
    }
}

fn reference<'a>(
    exercise: &'a Exercise,
    name: &'a Id,
    files: &'a Files,
    packs: &'a HashMap<Id, Pack>,
    found: &mut Vec<Diagnostic>,
) -> Option<Reference<'a>> {
    let solution = exercise.dir().join("solution").join(name.as_str());
    let Some(pack) = packs.get(name) else {
        let message = format!("no language pack {}", name.as_str());
        found.push(Diagnostic::file(&solution, message));
        return None;
    };
    match pack.runs(exercise.suites().get(name), files) {
        Ok(runs) => Some(Reference {
            name,
            pack,
            files,
            runs,
        }),
        Err(Unjudgeable::NoUnitRunner) => {
            let tests = exercise.dir().join("assessment").join(name.as_str());
            found.push(Diagnostic::file(&tests, "the pack has no unit-test runner"));
            None
        }
        Err(Unjudgeable::NoSource) => {
            let source = pack.stdio().source().as_str();
            let message = format!("the pack runs {source}, which is missing");
            found.push(Diagnostic::file(&solution, message));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process,
    };

    use content::MANIFEST;
    use publisher::validate;

    use super::*;
    use crate::read_packs;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn packs() -> HashMap<Id, Pack> {
        read_packs(&root().join("packs/languages")).unwrap()
    }

    // `sum` with one hidden case, plus these files
    fn content(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let content = env::temp_dir().join(format!("judge-prove-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&content);
        let base = [
            ("statement.md", "# Somme"),
            (MANIFEST, "title = \"Somme\"\n[code]\ntime_ms = 2000\n"),
            ("assessment/hidden/cases.toml", "[[case]]\nname = \"big\"\n"),
            ("assessment/hidden/big.in", "1 2"),
            ("assessment/hidden/big.out", "3"),
        ];
        for (path, text) in base.iter().chain(files) {
            let file = content.join("exercises/sum").join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        fs::create_dir_all(content.join("activities")).unwrap();
        content
    }

    fn found(content: &Path, packs: &HashMap<Id, Pack>) -> Vec<(PathBuf, String)> {
        let validated = validate(content).unwrap();
        match plan(&validated, packs) {
            Err(Failure::Invalid(found)) => found
                .into_iter()
                .map(|diagnostic| (diagnostic.file, diagnostic.message))
                .collect(),
            other => panic!("expected diagnostics, got {other:?}"),
        }
    }

    fn sum(content: &Path, path: &str) -> PathBuf {
        content.join("exercises/sum").join(path)
    }

    #[test]
    fn examples_run_on_cases() {
        let validated = validate(&root().join("examples/content")).unwrap();
        let packs = packs();
        for proving in plan(&validated, &packs).unwrap() {
            assert!(!proving.cases.is_empty(), "{}", proving.id.as_str());
            for reference in proving.references {
                assert_eq!(reference.runs, Runs::Cases);
            }
        }
    }

    #[test]
    fn reference_gets_half_time() {
        let content = content("time", &[("solution/python/main.py", "print(3)\n")]);
        let validated = validate(&content).unwrap();
        let packs = packs();
        let plan = plan(&validated, &packs).unwrap();
        assert_eq!(plan[0].time, Duration::from_secs(1));
        assert_eq!(plan[0].cases.len(), 1);
    }

    #[test]
    fn unit_pack_runs_tests() {
        let content = content(
            "unit",
            &[
                (
                    "assessment/c/visible/test_sum.c",
                    "void test_sum(void) {}\n",
                ),
                ("solution/c/sum.c", "int sum;\n"),
            ],
        );
        let validated = validate(&content).unwrap();
        let packs = packs();
        let plan = plan(&validated, &packs).unwrap();
        let suites =
            &validated.exercises()[&"sum".parse().unwrap()].suites()[&"c".parse().unwrap()];
        assert_eq!(plan[0].references[0].runs, Runs::Tests(suites));
        assert!(plan[0].cases.is_empty());
    }

    #[test]
    fn unknown_pack_is_named() {
        let content = content("unknown", &[("solution/cobol/main.cob", "STOP RUN.\n")]);
        let message = "no language pack cobol".to_string();
        assert_eq!(
            found(&content, &packs()),
            [(sum(&content, "solution/cobol"), message)]
        );
    }

    #[test]
    fn missing_source_is_named() {
        let content = content("source", &[("solution/python/sum.py", "print(3)\n")]);
        let message = "the pack runs main.py, which is missing".to_string();
        assert_eq!(
            found(&content, &packs()),
            [(sum(&content, "solution/python"), message)]
        );
    }

    #[test]
    fn unit_tests_need_runner() {
        let content = content(
            "runner",
            &[
                (
                    "assessment/c/visible/test_sum.c",
                    "void test_sum(void) {}\n",
                ),
                ("solution/c/sum.c", "int sum;\n"),
            ],
        );
        let without_unit = content.with_extension("packs");
        fs::create_dir_all(without_unit.join("c")).unwrap();
        let python = root().join("packs/languages/python/pack.toml");
        fs::copy(python, without_unit.join("c/pack.toml")).unwrap();
        let message = "the pack has no unit-test runner".to_string();
        assert_eq!(
            found(&content, &read_packs(&without_unit).unwrap()),
            [(sum(&content, "assessment/c"), message)]
        );
    }

    #[test]
    fn choice_item_is_refused() {
        let content = content(
            "choice",
            &[
                (
                    "assessment/choice.toml",
                    "selection = \"one\"\nweights = [1, 0]\n",
                ),
                ("solution/python/main.py", "print(3)\n"),
            ],
        );
        let message = "a choice item cannot be proven".to_string();
        assert_eq!(
            found(&content, &packs()),
            [(sum(&content, "assessment/choice.toml"), message)]
        );
    }
}
