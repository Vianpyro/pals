//! The references of validated content, each planned as a student's work in its pack (ADR-0048)

use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::Path,
    time::Duration,
};

use content::{
    Compare, Diagnostic, Diagnostics, Family, Suites, Visibility,
    assessment::{Assessment, Case, Data, Recipe, Source, read_assessment},
};
use contracts::{Files, Id};
use publisher::{
    DataDigest, Exercise, Failure, GeneratedDigests, Generator, PackDigest, Proof, Validated,
};

use crate::{
    Artifact, BuildFailure, Cases, JobKind, Judged, Pack, Runs, TestResult, Tested, Tests,
    Unjudgeable, Verdict, judge_cases, judge_tests, suite::Nonce,
};

mod expected;
mod fix;
mod generate;
use expected::expected_outputs;
pub use fix::fix;
use generate::generate;

#[derive(Debug)]
struct Proving<'a> {
    id: &'a Id,
    exercise: &'a Exercise,
    /// Half the time limit, so a correct student solution of the same speed keeps a margin
    time: Duration,
    /// The cases whose data are written. Empty when every reference runs unit tests
    cases: Vec<(Visibility, Case<Data>)>,
    generated: Vec<GeneratedCase>,
    generators: Vec<(&'a Id, &'a Generator, &'a Pack)>,
    validators: BTreeMap<Id, Id>,
    compare: Compare,
    references: Vec<Reference<'a>>,
}

#[derive(Debug)]
struct GeneratedCase {
    visibility: Visibility,
    name: Id,
    recipe: Recipe,
}

impl Proving<'_> {
    // A generated case has no file of its own to name
    fn refused(&self, visibility: Visibility, case: &Id, why: &str) -> Diagnostic {
        let assessment = self.exercise.dir().join("assessment");
        let list = assessment.join(visibility.dir()).join("cases.toml");
        Diagnostic::file(&list, format!("{}: {why}", case.as_str()))
    }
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
    artifact: &Artifact,
) -> Result<Proof, Failure> {
    let mut found = Vec::new();
    let mut generated = GeneratedDigests::new();
    for proving in plan(validated, packs)? {
        match prove_exercise(&proving, artifact).await {
            Ok(digests) => {
                generated.insert(proving.id.clone(), digests);
            }
            Err(Failure::Invalid(refused)) => found.extend(refused),
            Err(error) => return Err(error),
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
    Ok(Proof::new(validated, |pack| digests[pack], generated))
}

/// The digests of the generated data, which `artifact` receives
async fn prove_exercise(
    proving: &Proving<'_>,
    artifact: &Artifact,
) -> Result<BTreeMap<Id, DataDigest>, Failure> {
    let mut found = Vec::new();
    for reference in &proving.references {
        found.extend(run(proving, reference).await?);
    }
    let generated = generate(proving, &mut found).await?;
    found.extend(refused_inputs(proving, &generated));
    // A reference that fails a written case has no say in what the others expect
    Diagnostics::check(found)?;
    if generated.is_empty() {
        return Ok(BTreeMap::new());
    }

    let dir = proving.exercise.dir();
    let inputs: Vec<&[u8]> = generated
        .iter()
        .map(|(_, input)| input.as_slice())
        .collect();
    let outputs = expected_outputs(
        dir,
        &proving.references,
        &inputs,
        proving.compare,
        proving.time,
    )
    .await?;

    let mut found = Vec::new();
    let mut digests = BTreeMap::new();
    for ((case, input), output) in generated.into_iter().zip(outputs) {
        match output {
            Ok(expected) if case.visibility == Visibility::Visible && !is_text(&expected) => {
                let why = "the references wrote an output that is not UTF-8";
                found.push(proving.refused(case.visibility, &case.name, why));
            }
            Ok(expected) => {
                let data = Data { input, expected };
                artifact.add(case.visibility, proving.id, &case.name, &data)?;
                digests.insert(case.name.clone(), DataDigest::of(&data));
            }
            Err(whys) => found.extend(
                whys.iter()
                    .map(|why| proving.refused(case.visibility, &case.name, why)),
            ),
        }
    }
    Diagnostics::check(found)?;
    Ok(digests)
}

/// What `validate` cannot tell before the generators run
fn refused_inputs(
    proving: &Proving<'_>,
    generated: &[(&GeneratedCase, Vec<u8>)],
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (case, input) in generated {
        if case.visibility == Visibility::Visible && !is_text(input) {
            let why = format!(
                "generators/{} wrote an input that is not UTF-8",
                case.recipe.by.as_str()
            );
            found.push(proving.refused(case.visibility, &case.name, &why));
        }
    }
    let written = proving
        .cases
        .iter()
        .map(|(_, case)| (&case.name, &case.data.input));
    let generated = generated.iter().map(|(case, input)| (&case.name, input));
    let inputs: BTreeMap<&Id, &Vec<u8>> = written.chain(generated).collect();
    for (validator, example) in &proving.validators {
        let same = inputs
            .get(validator)
            .zip(inputs.get(example))
            .is_some_and(|(one, other)| one == other);
        if same {
            let why = "same input as its example: validates nothing";
            found.push(proving.refused(Visibility::Hidden, validator, why));
        }
    }
    found
}

// A visible case is published as JSON text
fn is_text(bytes: &[u8]) -> bool {
    str::from_utf8(bytes).is_ok()
}

fn plan<'a>(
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
    let assessment = if stdio {
        read_assessment(exercise.dir(), code.visible_cases)
            .map_err(|refused| found.extend(refused))
            .ok()
    } else {
        None
    };
    let validators = assessment.as_ref().map(Assessment::validators);
    let authored = assessment.map(Assessment::into_cases).unwrap_or_default();
    let mut cases = Vec::new();
    let mut generated = Vec::new();
    for (visibility, Case { name, title, data }) in authored {
        match data {
            Source::Written(data) => cases.push((visibility, Case { name, title, data })),
            Source::Generated(recipe) => generated.push(GeneratedCase {
                visibility,
                name,
                recipe,
            }),
        }
    }
    let generators = exercise
        .generators()
        .iter()
        .filter_map(|(name, generator)| {
            let dir = exercise.dir().join("generators").join(name.as_str());
            let pack = known_pack(&dir, &generator.pack, packs, found)?;
            match pack.runs(None::<()>, &generator.files) {
                Ok(_) => Some((name, generator, pack)),
                Err(_) => {
                    found.push(no_source(&dir.join(generator.pack.as_str()), pack));
                    None
                }
            }
        });
    let generators = generators.collect();
    Proving {
        id,
        exercise,
        time: code.time.get() / 2,
        cases,
        generated,
        generators,
        validators: validators.unwrap_or_default(),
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
    let solution = exercise.dir().join("solution");
    let pack = known_pack(&solution, name, packs, found)?;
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
            found.push(no_source(&solution.join(name.as_str()), pack));
            None
        }
    }
}

fn known_pack<'a>(
    program: &Path,
    name: &Id,
    packs: &'a HashMap<Id, Pack>,
    found: &mut Vec<Diagnostic>,
) -> Option<&'a Pack> {
    let pack = packs.get(name);
    if pack.is_none() {
        let message = format!("no language pack {}", name.as_str());
        found.push(Diagnostic::file(&program.join(name.as_str()), message));
    }
    pack
}

fn no_source(program: &Path, pack: &Pack) -> Diagnostic {
    let source = pack.stdio().source().as_str();
    Diagnostic::file(program, format!("the pack runs {source}, which is missing"))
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

    use content::{COURSE, MANIFEST, assessment::Generated};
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
        fs::write(content.join(COURSE), "locale = \"fr\"\n").unwrap();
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

    const LARGE: &str = "[[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n";
    const BIG_VALIDATES: &str = "[[case]]\nname = \"big\"\nvalidates = \"large\"\n";

    // `sum` with `large` generated beside `big`, and these files
    fn generated(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let list = "[[case]]\nname = \"big\"\n\
                    [[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n";
        let mut all = vec![
            ("assessment/hidden/cases.toml", list),
            ("solution/python/main.py", "print(3)\n"),
        ];
        all.extend(files);
        content(name, &all)
    }

    #[test]
    fn generator_needs_known_pack() {
        let content = generated(
            "generator-pack",
            &[("generators/big/cobol/main.cob", "STOP RUN.\n")],
        );
        let message = "no language pack cobol".to_string();
        assert_eq!(
            found(&content, &packs()),
            [(sum(&content, "generators/big/cobol"), message)]
        );
    }

    #[test]
    fn generator_needs_source() {
        let content = generated(
            "generator-source",
            &[("generators/big/python/big.py", "print(1)\n")],
        );
        let message = "the pack runs main.py, which is missing".to_string();
        assert_eq!(
            found(&content, &packs()),
            [(sum(&content, "generators/big/python"), message)]
        );
    }

    // `large`, generated, shown as an example that `big` validates
    fn example(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let mut all = vec![
            ("assessment/visible/cases.toml", LARGE),
            ("assessment/hidden/cases.toml", BIG_VALIDATES),
            ("generators/big/python/main.py", "print(7)\n"),
            ("solution/python/main.py", "print(3)\n"),
        ];
        all.extend(files);
        content(name, &all)
    }

    // The messages about the input that `large` got from its generator
    fn refused(content: &Path, input: &[u8]) -> Vec<(PathBuf, String)> {
        let validated = validate(content).unwrap();
        let packs = packs();
        let plan = plan(&validated, &packs).unwrap();
        let generated = [(&plan[0].generated[0], input.to_vec())];
        let found = refused_inputs(&plan[0], &generated).into_iter();
        found.map(|found| (found.file, found.message)).collect()
    }

    #[test]
    fn validator_repeats_example() {
        let content = example("repeats", &[]);
        assert_eq!(refused(&content, b"1 3"), []);
        let message = "big: same input as its example: validates nothing".to_string();
        assert_eq!(
            refused(&content, b"1 2"),
            [(sum(&content, "assessment/hidden/cases.toml"), message)]
        );
    }

    #[test]
    fn ungenerated_input_is_not_same() {
        let other = LARGE
            .replace("large", "other")
            .replace("seed = 7", "seed = 8");
        let hidden = format!("{BIG_VALIDATES}{other}validates = \"large\"\n");
        let content = example("ungenerated", &[("assessment/hidden/cases.toml", &hidden)]);
        let validated = validate(&content).unwrap();
        let packs = packs();
        let plan = plan(&validated, &packs).unwrap();
        assert!(refused_inputs(&plan[0], &[]).is_empty());
    }

    #[test]
    fn visible_input_is_text() {
        let content = example("binary-input", &[]);
        let message = "large: generators/big wrote an input that is not UTF-8".to_string();
        assert_eq!(
            refused(&content, b"\xff"),
            [(sum(&content, "assessment/visible/cases.toml"), message)]
        );
    }

    #[test]
    fn hidden_input_may_be_binary() {
        let content = generated(
            "binary-hidden",
            &[("generators/big/python/main.py", "print(7)\n")],
        );
        assert_eq!(refused(&content, b"\xff"), []);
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
        let name = Nonce::new().unwrap();
        let artifact = env::temp_dir().join(format!("judge-proof-{}", name.as_str()));
        let artifact = Artifact::create(&artifact).unwrap();
        prove(&validated, &packs(), &dir, &artifact).await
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
        assert!(json["meetings"]["generated"]["largest"].is_string());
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

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn generated_case_is_proven() {
        let source = "import sys; print(sys.argv[1])\n";
        let content = generated("generated", &[("generators/big/python/main.py", source)]);
        let validated = validate(&content).unwrap();
        let dir = content.with_extension("proof");
        let artifact = Artifact::create(&dir).unwrap();
        let packs_dir = root().join("packs/languages");
        let proof = prove(&validated, &packs(), &packs_dir, &artifact)
            .await
            .unwrap();
        artifact.finish(&proof).unwrap();

        let data = Generated::within(&dir, Visibility::Hidden)
            .read(&"sum".parse().unwrap(), &"large".parse().unwrap())
            .unwrap();
        assert_eq!(
            (&data.input[..], &data.expected[..]),
            (&b"7\n"[..], &b"3\n"[..])
        );
        let json = serde_json::to_value(proof).unwrap();
        let digest = serde_json::to_value(DataDigest::of(&data)).unwrap();
        assert_eq!(
            json["sum"]["generated"],
            serde_json::json!({ "large": digest })
        );
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn every_failure_is_named() {
        let content = generated(
            "generated-crash",
            &[
                ("generators/big/python/main.py", "raise SystemExit(1)\n"),
                ("solution/python/main.py", "print(4)\n"),
            ],
        );
        let wrong = "solution/python: wrong answer".to_string();
        let crashed = "large: generators/big: crashed".to_string();
        assert_eq!(
            failures(&content).await,
            [
                (sum(&content, "assessment/hidden/big.in"), wrong),
                (sum(&content, "assessment/hidden/cases.toml"), crashed),
            ]
        );
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn unbuilt_generator_is_named() {
        let content = generated(
            "generated-unbuilt",
            &[("generators/big/c/main.c", "int main(\n")],
        );
        let message = "does not build".to_string();
        assert_eq!(
            failures(&content).await,
            [(sum(&content, "generators/big/c"), message)]
        );
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn repeated_input_is_named() {
        let content = example(
            "repeated",
            &[("generators/big/python/main.py", "print('1 2', end='')\n")],
        );
        let message = "big: same input as its example: validates nothing".to_string();
        assert_eq!(
            failures(&content).await,
            [(sum(&content, "assessment/hidden/cases.toml"), message)]
        );
    }

    // Right on `big`, and not UTF-8 on `large`
    const BINARY: (&str, &str) = (
        "solution/python/main.py",
        "import sys\nsys.stdout.buffer.write(b'3' if input() == '1 2' else b'\\xff')\n",
    );

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn hidden_output_may_be_binary() {
        let generator = ("generators/big/python/main.py", "print(7)\n");
        let content = generated("binary-hidden-output", &[generator, BINARY]);
        proven(&content).await.unwrap();
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn binary_output_is_named() {
        let content = example("binary-output", &[BINARY]);
        let message = "large: the references wrote an output that is not UTF-8".to_string();
        assert_eq!(
            failures(&content).await,
            [(sum(&content, "assessment/visible/cases.toml"), message)]
        );
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn disagreement_is_named() {
        let c = "#include <stdio.h>\nint main(void) { int n; scanf(\"%d\", &n); puts(n == 1 ? \"3\" : \"4\"); }\n";
        let content = generated(
            "generated-disagree",
            &[
                ("generators/big/python/main.py", "print(7)\n"),
                ("solution/c/main.c", c),
            ],
        );
        let message = "large: solution/c and solution/python disagree".to_string();
        assert_eq!(
            failures(&content).await,
            [(sum(&content, "assessment/hidden/cases.toml"), message)]
        );
    }
}
