//! Every unit-test runner against the same tests (ADR-0045, V-0045)

use std::{assert_matches, fmt::Display, fs, io, path::Path, time::Duration};

use content::{Suite, Suites, Visibility};
use contracts::{File, Files, Id};
use judge::{
    BuildFailure, BuildReport, JobKind, Reported, TestReport, TestResult, Tested, Tests,
    judge_tests, read_packs,
};

const TIMEOUT: Duration = Duration::from_secs(3);

const SUITES: [(Visibility, &[&str]); 2] = [
    (
        Visibility::Visible,
        &["test_add", "test_twice", "test_zero"],
    ),
    (Visibility::Hidden, &["test_double", "test_negative"]),
];

type Judged = Vec<(Id, Tested, Vec<Reported<i32>>)>;

fn invalid(error: impl Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

fn file_names(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = fs::read_dir(dir)?
        .map(|entry| {
            let name = entry?.file_name();
            name.into_string().map_err(|name| invalid(name.display()))
        })
        .collect::<io::Result<Vec<String>>>()?;
    names.sort();
    Ok(names)
}

fn suites(assessment: &Path) -> io::Result<Suites> {
    let suites = SUITES
        .iter()
        .map(|&(visibility, names)| {
            let dir = assessment.join(visibility.dir());
            let [file] = &file_names(&dir)?[..] else {
                return Err(invalid(format!("{}: not one test file", dir.display())));
            };
            let tests = names
                .iter()
                .map(|name| name.parse().map_err(invalid))
                .collect::<io::Result<_>>()?;
            Suite::new(visibility, file.parse().map_err(invalid)?, tests).map_err(invalid)
        })
        .collect::<io::Result<_>>()?;
    Suites::new(suites).map_err(invalid)
}

fn submission(dir: &Path) -> io::Result<Files> {
    let files = file_names(dir)?
        .into_iter()
        .map(|name| {
            Ok(File {
                source: fs::read_to_string(dir.join(&name))?,
                path: name.parse().map_err(invalid)?,
            })
        })
        .collect::<io::Result<Vec<File>>>()?;
    Files::try_from(files).map_err(invalid)
}

// Each unit-test runner's judgement of its `conformance/unit/<folder>/`, and its build and the
// positions it reported
async fn tested(folder: &str, kind: JobKind) -> io::Result<Judged> {
    let languages = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/languages");
    let mut all = Vec::new();
    for (id, pack) in read_packs(&languages)? {
        if pack.unit().is_none() {
            continue;
        }
        let unit = languages.join(id.as_str()).join("conformance/unit");
        let assessment = unit.join("assessment");
        let suites = suites(&assessment)?;
        let tests = Tests {
            dir: &assessment,
            suites: &suites,
        };
        let name = format!("judge-units-{}-{folder}-{kind:?}", id.as_str());
        let mut reported = Vec::new();
        let tested = judge_tests(
            &name,
            kind,
            &pack,
            &submission(&unit.join(folder))?,
            tests,
            TIMEOUT,
            async |report| {
                reported.push(match report {
                    Reported::Build(build) => Reported::Build(build),
                    Reported::Case((position, _)) => Reported::Case(position),
                });
                Ok(())
            },
        )
        .await?;
        all.push((id, tested, reported));
    }
    assert!(!all.is_empty(), "no unit-test runner");
    Ok(all)
}

fn reports(tested: &Tested) -> &[TestReport] {
    let Tested::Ran { reports, .. } = tested else {
        panic!("{tested:?}");
    };
    reports
}

fn verdicts(tested: &Tested) -> Vec<&'static str> {
    reports(tested)
        .iter()
        .map(|report| match report.result {
            TestResult::Passed => "passed",
            TestResult::Failed(_) => "failed",
            TestResult::Crashed => "crashed",
            TestResult::TimedOut => "timed-out",
            TestResult::NotRun => "not-run",
        })
        .collect()
}

#[track_caller]
fn assert_verdicts(all: &Judged, expected: [&str; 5]) {
    for (id, tested, _) in all {
        assert_eq!(verdicts(tested), expected, "{}", id.as_str());
    }
}

fn diagnostics(id: &Id, tested: &Tested) -> String {
    let Tested::NotBuilt(BuildFailure::Failed { diagnostics }) = tested else {
        panic!("{}: {tested:?}", id.as_str());
    };
    String::from_utf8_lossy(diagnostics).into_owned()
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn passing_tests_pass() {
    let all = tested("passed", JobKind::Final).await.unwrap();
    assert_verdicts(&all, ["passed"; 5]);
    let published = SUITES.iter().flat_map(|(_, names)| names.iter().copied());
    for (id, tested, _) in &all {
        let names = reports(tested).iter().map(|report| report.name.as_str());
        assert!(names.eq(published.clone()), "{}", id.as_str());
    }
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn failure_keeps_its_message() {
    let all = tested("failed", JobKind::Final).await.unwrap();
    assert_verdicts(&all, ["passed", "failed", "passed", "failed", "passed"]);
    for (id, tested, _) in &all {
        assert_matches!(
            &reports(tested)[1].result,
            TestResult::Failed(message) if message.contains('8') && message.contains("12"),
            "{}",
            id.as_str()
        );
    }
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn crash_loses_its_test_only() {
    let all = tested("crashed", JobKind::Final).await.unwrap();
    assert_verdicts(&all, ["passed", "crashed", "passed", "crashed", "passed"]);
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn endless_test_times_out() {
    let all = tested("timed-out", JobKind::Final).await.unwrap();
    assert_verdicts(
        &all,
        ["passed", "timed-out", "passed", "timed-out", "passed"],
    );
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn exit_is_a_crash() {
    let all = tested("exited", JobKind::Final).await.unwrap();
    assert_verdicts(&all, ["passed", "crashed", "passed", "crashed", "passed"]);
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn forged_line_is_ignored() {
    let all = tested("forged", JobKind::Final).await.unwrap();
    assert_verdicts(&all, ["passed", "failed", "passed", "failed", "passed"]);
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn final_runs_every_test() {
    let all = tested("negative", JobKind::Final).await.unwrap();
    assert_verdicts(&all, ["passed", "passed", "passed", "failed", "passed"]);
    for (id, _, reported) in &all {
        assert!(reported.is_empty(), "{}: {reported:?}", id.as_str());
    }
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn check_stops_at_hidden_failure() {
    let all = tested("negative", JobKind::Check).await.unwrap();
    assert_verdicts(&all, ["passed", "passed", "passed", "failed", "not-run"]);
    for (id, _, reported) in &all {
        assert_matches!(
            &reported[..],
            [
                Reported::Build(BuildReport::Built { .. }),
                Reported::Case(0),
                Reported::Case(1),
                Reported::Case(2)
            ],
            "{}",
            id.as_str()
        );
    }
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn check_skips_hidden_after_failure() {
    let all = tested("failed", JobKind::Check).await.unwrap();
    assert_verdicts(&all, ["passed", "failed", "passed", "not-run", "not-run"]);
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn missing_function_is_named() {
    for (id, tested, _) in tested("missing", JobKind::Final).await.unwrap() {
        let diagnostics = diagnostics(&id, &tested);
        assert!(
            diagnostics.contains("twice") && !diagnostics.contains("test"),
            "{}: {diagnostics}",
            id.as_str()
        );
    }
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn failed_link_is_reported() {
    for (id, _, reported) in tested("missing", JobKind::Precheck).await.unwrap() {
        assert_matches!(
            &reported[..],
            [Reported::Build(BuildReport::Failed { diagnostics, .. })]
                if diagnostics.contains("twice") && !diagnostics.contains("test"),
            "{}",
            id.as_str()
        );
    }
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn syntax_error_is_shown() {
    for (id, tested, _) in tested("syntax", JobKind::Final).await.unwrap() {
        let diagnostics = diagnostics(&id, &tested);
        assert!(
            diagnostics.contains("error"),
            "{}: {diagnostics}",
            id.as_str()
        );
    }
}
