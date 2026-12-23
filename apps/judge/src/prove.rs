//! The references of validated content, each planned as a student's work in its pack (ADR-0048)

use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::Path,
    time::Duration,
};

use content::{
    Compare, Diagnostic, Diagnostics, Family, Suites, Visibility,
    assessment::{Assessment, Case, Data, read_assessment},
};
use contracts::{Files, Id};
use publisher::{Exercise, Failure, PackDigest, Proof, Validated};

use crate::{
    BuildFailure, Cases, JobKind, Judged, Pack, Runs, TestResult, Tested, Tests, Unjudgeable,
    Verdict, judge_cases, judge_tests, suite::Nonce,
};

mod fix;
pub use fix::fix;

#[derive(Debug)]
struct Proving<'a> {
    exercise: &'a Exercise,
    /// Half the time limit, so a correct student solution of the same speed keeps a margin
    time: Duration,
    /// Empty when every reference runs unit tests
    cases: Vec<(Visibility, Case<Data>)>,
    compare: Compare,
    references: Vec<Reference<'a>>,
}

#[derive(Debug)]
struct Reference<'a> {
    name: &'a Id,
    pack: &'a Pack,
    files: &'a Files,
    runs: Runs<&'a Suites>,
}

/// Every reference run as a student's work, one sandbox at a time so an open sitting keeps its judge
pub async fn prove(
    validated: &Validated,
    packs: &HashMap<Id, Pack>,
    dir: &Path,
) -> Result<Proof, Failure> {
    let mut found = Vec::new();
    for proving in plan(validated, packs)? {
        for reference in &proving.references {
            found.extend(run(&proving, reference).await?);
        }
    }
    Diagnostics::check(found)?;
    let digests = packs
        .keys()
        .map(|id| {
            let toml = fs::read(dir.join(id.as_str()).join("pack.toml"))?;
            Ok((id, PackDigest::of(&toml)))
        })
        .collect::<io::Result<HashMap<_, _>>>()?;
    Ok(Proof::new(validated, |pack| digests[pack], BTreeMap::new()))
}

fn plan<'a>(
    validated: &'a Validated,
    packs: &'a HashMap<Id, Pack>,
) -> Result<Vec<Proving<'a>>, Failure> {
    let mut found = Vec::new();
    let mut plan = Vec::new();
    for exercise in validated.exercises().values() {
        let choice = exercise.dir().join("assessment/choice.toml");
        if choice.try_exists()? {
            found.push(Diagnostic::file(&choice, "a choice item cannot be proven"));
        } else {
            plan.push(proving(exercise, packs, &mut found));
        }
    }
    Diagnostics::check(found)?;
    Ok(plan)
}

fn proving<'a>(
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
            .into_iter()
            .filter_map(|(visibility, case)| {
                let case = case.resolve(|name| {
                    let list = exercise.dir().join("assessment").join(visibility.dir());
                    let message = format!("{}: a generated case: not yet supported", name.as_str());
                    Err(Diagnostic::file(&list.join("cases.toml"), message))
                });
                let case = case.map_err(|refused| found.push(refused)).ok()?;
                Some((visibility, case))
            })
            .collect()
    } else {
        Vec::new()
    };
    Proving {
        exercise,
        time: code.time.get() / 2,
        cases,
        compare: code.compare,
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

// Names a case or a test, never its content, since a content repository's CI log may be public
async fn run(proving: &Proving<'_>, reference: &Reference<'_>) -> io::Result<Vec<Diagnostic>> {
    let dir = proving.exercise.dir();
    let pack = reference.name.as_str();
    let solution = dir.join("solution").join(pack);
    let name = format!("prove-{}", Nonce::new()?.as_str());
    let (runner, files, time) = (reference.pack, reference.files, proving.time);
    let found = match reference.runs {
        Runs::Cases => {
            let cases = Cases {
                list: &proving.cases,
                compare: proving.compare,
            };
            let kind = JobKind::Final;
            match judge_cases(&name, kind, runner, files, cases, time, async |_| Ok(())).await? {
                Judged::NotBuilt(failure) => vec![not_built(&solution, &failure)],
                Judged::Ran { verdicts, .. } => cases
                    .list
                    .iter()
                    .zip(verdicts)
                    .filter(|(_, verdict)| *verdict != Verdict::Passed)
                    .map(|((visibility, case), verdict)| {
                        let input = format!("{}.in", case.name.as_str());
                        let file = dir.join("assessment").join(visibility.dir()).join(input);
                        Diagnostic::file(
                            &file,
                            format!("solution/{pack}: {}", case_failure(verdict)),
                        )
                    })
                    .collect(),
            }
        }
        Runs::Tests(suites) => {
            let tests = dir.join("assessment").join(pack);
            let unit = Tests {
                dir: &tests,
                suites,
            };
            let kind = JobKind::Final;
            match judge_tests(&name, kind, runner, files, unit, time, async |_| Ok(())).await? {
                Tested::NotBuilt(failure) => vec![not_built(&solution, &failure)],
                Tested::Ran { reports, .. } => suites
                    .as_slice()
                    .iter()
                    .flat_map(|suite| suite.tests().iter().map(move |_| suite.path()))
                    .zip(reports)
                    .filter(|(_, report)| report.result != TestResult::Passed)
                    .map(|(suite, report)| {
                        let message = format!(
                            "{}: solution/{pack}: {}",
                            report.name.as_str(),
                            test_failure(&report.result)
                        );
                        Diagnostic::file(&tests.join(suite), message)
                    })
                    .collect(),
            }
        }
    };
    Ok(found)
}

// The compiler's output may quote the reference or a hidden test
fn not_built(solution: &Path, failure: &BuildFailure) -> Diagnostic {
    let message = match failure {
        BuildFailure::Failed { .. } => "does not build",
        BuildFailure::TimedOut => "build timed out",
    };
    Diagnostic::file(solution, message)
}

fn case_failure(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Passed => "passed",
        Verdict::WrongAnswer => "wrong answer",
        Verdict::WrongFormat => "wrong format",
        Verdict::Failed => "failed",
        Verdict::Crashed => "crashed",
        Verdict::TimedOut => "timed out within half of time_ms",
        Verdict::NotRun => "not run",
    }
}

fn test_failure(result: &TestResult) -> &'static str {
    match result {
        TestResult::Passed => "passed",
        TestResult::Failed(_) => "failed",
        TestResult::Crashed => "crashed",
        TestResult::TimedOut => "timed out within half of time_ms",
        TestResult::NotRun => "not run",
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

    pub(super) fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    pub(super) fn packs() -> HashMap<Id, Pack> {
        read_packs(&root().join("packs/languages")).unwrap()
    }

    // `sum` with one hidden case, plus these files
    pub(super) fn content(name: &str, files: &[(&str, &str)]) -> PathBuf {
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

    pub(super) fn sum(content: &Path, path: &str) -> PathBuf {
        content.join("exercises/sum").join(path)
    }

    #[test]
    fn examples_run_on_cases() {
        let validated = validate(&root().join("examples/content")).unwrap();
        let packs = packs();
        for proving in plan(&validated, &packs).unwrap() {
            assert!(!proving.cases.is_empty(), "{:?}", proving.exercise.dir());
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
    fn generated_case_unsupported() {
        let content = content(
            "generated",
            &[
                (
                    "assessment/hidden/cases.toml",
                    "[[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n",
                ),
                ("generators/big/python/main.py", "print(1)\n"),
                ("solution/python/main.py", "print(3)\n"),
            ],
        );
        for file in ["big.in", "big.out"] {
            fs::remove_file(sum(&content, "assessment/hidden").join(file)).unwrap();
        }
        let message = "large: a generated case: not yet supported".to_string();
        assert_eq!(
            found(&content, &packs()),
            [(sum(&content, "assessment/hidden/cases.toml"), message)]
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

    async fn proven(content: &Path) -> Result<Proof, Failure> {
        let validated = validate(content).unwrap();
        let dir = root().join("packs/languages");
        prove(&validated, &packs(), &dir).await
    }

    async fn failures(content: &Path) -> Vec<(PathBuf, String)> {
        match proven(content).await {
            Err(Failure::Invalid(found)) => found
                .into_iter()
                .map(|diagnostic| (diagnostic.file, diagnostic.message))
                .collect(),
            other => panic!("expected diagnostics, got {other:?}"),
        }
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn examples_are_proven() {
        let proof = proven(&root().join("examples/content")).await.unwrap();
        let json = serde_json::to_value(proof).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 6);
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn wrong_output_is_named() {
        let content = content("wrong", &[("solution/python/main.py", "print(4)\n")]);
        let message = "solution/python: wrong answer".to_string();
        let case = sum(&content, "assessment/hidden/big.in");
        assert_eq!(failures(&content).await, [(case, message)]);
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn wrong_layout_is_named() {
        let content = content("layout", &[("solution/python/main.py", "print(' 3')\n")]);
        let message = "solution/python: wrong format".to_string();
        let case = sum(&content, "assessment/hidden/big.in");
        assert_eq!(failures(&content).await, [(case, message)]);
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn unbuilt_reference_is_named() {
        let content = content("unbuilt", &[("solution/c/main.c", "int main(\n")]);
        let message = "does not build".to_string();
        assert_eq!(
            failures(&content).await,
            [(sum(&content, "solution/c"), message)]
        );
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn failing_test_is_named() {
        let test = "#include \"unity.h\"\nint sum(int a, int b);\nvoid setUp(void) {}\nvoid tearDown(void) {}\n\
                    void test_sum(void) { TEST_ASSERT_EQUAL_INT(3, sum(1, 2)); }\n";
        let content = content(
            "test",
            &[
                ("assessment/c/visible/test_sum.c", test),
                (
                    "solution/c/sum.c",
                    "int sum(int a, int b) { return a - b; }\n",
                ),
            ],
        );
        let message = "test_sum: solution/c: failed".to_string();
        let suite = sum(&content, "assessment/c/visible/test_sum.c");
        assert_eq!(failures(&content).await, [(suite, message)]);
    }
}
