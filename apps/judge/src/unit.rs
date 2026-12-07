//! Submissions run on every unit test of an exercise, one program per suite (ADR-0045)

use std::{fs::File, io, io::Write, path::Path, time::Duration};

use content::{Suite, Suites, TestName, Visibility};
use contracts::Files;

use crate::{
    Build, BuildFailure, BuildReport, JobKind, Pack, Reported, Submission, TestReport, UnitRunner,
    judging::COMPILE_TIMEOUT,
    sandbox::{BUILD, Progress, Step, build_in_sandbox, run_suite_in_sandbox},
    suite::{Nonce, RunReader, TestResult, suite_source},
};

/// A pack's unit tests in an exercise: its `assessment/<pack>/`, and its suites in published order
#[derive(Clone, Copy)]
pub struct Tests<'a> {
    pub dir: &'a Path,
    pub suites: &'a Suites,
}

#[derive(Debug)]
pub enum Tested {
    /// Every test judged, in published order
    Ran {
        build: Build,
        reports: Vec<TestReport>,
    },
    /// No test ran: a failed compilation or link passes none (ADR-0045)
    NotBuilt(BuildFailure),
}

pub async fn judge_tests(
    name: &str,
    kind: JobKind,
    pack: &Pack,
    files: &Files,
    tests: Tests<'_>,
    timeout: Duration,
    mut report: impl AsyncFnMut(Reported<(i32, &TestReport)>) -> io::Result<()>,
) -> io::Result<Tested> {
    let unit = pack.unit().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "the pack has no unit-test runner",
        )
    })?;
    let submission = Submission::write(name, files)?;
    let container = format!("{name}-compile");
    let command = unit.compile_command(files);
    let step = Step::Compile { compiler: None };
    let built = match build_in_sandbox(
        &container,
        pack,
        &submission,
        step,
        &command,
        COMPILE_TIMEOUT,
    )
    .await?
    {
        Ok(build) => link(name, pack, unit, &submission, tests)
            .await?
            .map(|programs| (build, programs)),
        Err(failure) => Err(failure),
    };
    // The compiler's warnings, or what failed: the linker's messages are shown only when it fails
    if kind.reports(Visibility::Visible) {
        let shown = BuildReport::new(built.as_ref().map(|(build, _)| build));
        report(Reported::Build(shown)).await?;
    }
    let (build, programs) = match built {
        Ok(built) => built,
        Err(failure) => return Ok(Tested::NotBuilt(failure)),
    };

    let mut runs = Runs {
        name,
        kind,
        pack,
        unit,
        submission: &submission,
        timeout,
        reports: Vec::new(),
        report,
    };
    for (suite, program) in tests.suites.as_slice().iter().zip(&programs) {
        runs.suite(suite, program).await?;
    }
    Ok(Tested::Ran {
        build,
        reports: runs.reports,
    })
}

/// Each suite's program, all linked before any runs
async fn link(
    name: &str,
    pack: &Pack,
    unit: &UnitRunner,
    submission: &Submission,
    tests: Tests<'_>,
) -> io::Result<Result<Vec<String>, BuildFailure>> {
    let step = Step::Link {
        runner: unit.runner(),
        tests: tests.dir,
    };
    let mut programs = Vec::with_capacity(tests.suites.as_slice().len());
    for (index, suite) in tests.suites.as_slice().iter().enumerate() {
        let source = format!("suite-{index}.c");
        File::create_new(submission.build().join(&source))?
            .write_all(suite_source(suite).as_bytes())?;
        let program = format!("{BUILD}/suite-{index}");
        let command = unit.link_command(&format!("{BUILD}/{source}"), &program);
        let container = format!("{name}-link-{index}");
        match build_in_sandbox(
            &container,
            pack,
            submission,
            step,
            &command,
            COMPILE_TIMEOUT,
        )
        .await?
        {
            Ok(_) => programs.push(program),
            Err(BuildFailure::Failed { diagnostics }) => {
                let diagnostics = unit.shown(&diagnostics);
                return Ok(Err(BuildFailure::Failed { diagnostics }));
            }
            Err(BuildFailure::TimedOut) => return Ok(Err(BuildFailure::TimedOut)),
        }
    }
    Ok(Ok(programs))
}

/// What every run of a job's tests shares, and the results so far, in published order
struct Runs<'a, R> {
    name: &'a str,
    kind: JobKind,
    pack: &'a Pack,
    unit: &'a UnitRunner,
    submission: &'a Submission,
    timeout: Duration,
    reports: Vec<TestReport>,
    report: R,
}

impl<R: AsyncFnMut(Reported<(i32, &TestReport)>) -> io::Result<()>> Runs<'_, R> {
    /// A suite's tests, run again without those done after a crash or a timeout (ADR-0033)
    async fn suite(&mut self, suite: &Suite, program: &str) -> io::Result<()> {
        let visibility = suite.visibility();
        let mut left = suite.tests();
        while !left.is_empty() {
            if self.stops(visibility) {
                let not_run = left.iter().map(|name| TestReport {
                    name: name.clone(),
                    result: TestResult::NotRun,
                });
                self.reports.extend(not_run);
                break;
            }
            let judged = self.run(visibility, program, left).await?;
            left = &left[judged..];
        }
        Ok(())
    }

    /// Past a failure a check runs no more hidden test (ADR-0040)
    fn stops(&self, visibility: Visibility) -> bool {
        !self.kind.runs_after_failure(visibility)
            && self
                .reports
                .iter()
                .any(|report| report.result != TestResult::Passed)
    }

    /// How many of `tests` one run judged: at least the first
    async fn run(
        &mut self,
        visibility: Visibility,
        program: &str,
        tests: &[TestName],
    ) -> io::Result<usize> {
        let nonce = Nonce::new()?;
        let mut reader = RunReader::new(&nonce, tests);
        let container = format!("{}-run", self.name);
        let command = self.unit.run_command(program, tests);
        let (pack, submission, timeout) = (self.pack, self.submission, self.timeout);
        let before = self.reports.len();
        let end = run_suite_in_sandbox(
            &container,
            pack,
            submission,
            &command,
            &nonce,
            timeout,
            async |line: &[u8]| {
                let Some((name, result)) = reader.line(line) else {
                    return Ok(Progress::Unchanged);
                };
                self.record(visibility, name, result).await?;
                Ok(if self.stops(visibility) {
                    Progress::Enough
                } else {
                    Progress::TestEnded
                })
            },
        )
        .await?;
        if let Some((name, result)) = reader.end(end) {
            self.record(visibility, name, result).await?;
        }
        Ok(self.reports.len() - before)
    }

    /// A visible tet is reported as soon as it ends (ADR-0030)
    async fn record(
        &mut self,
        visibility: Visibility,
        name: &TestName,
        result: TestResult,
    ) -> io::Result<()> {
        let report = TestReport {
            name: name.clone(),
            result,
        };
        if self.kind.reports(visibility) {
            let position = i32::try_from(self.reports.len()).map_err(io::Error::other)?;
            (self.report)(Reported::Case((position, &report))).await?;
        };
        self.reports.push(report);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_packs;
    use contracts::File;
    use std::{assert_matches, env};

    #[tokio::test]
    async fn pack_needs_unit_runner() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let packs = read_packs(&root.join("packs/languages")).unwrap();
        let python = &packs[&"python".parse().unwrap()];
        let files: Vec<File> = vec![File {
            path: "main.py".parse().unwrap(),
            source: String::new(),
        }];
        let test = "test_a".parse().unwrap();
        let suite = Suite::new(Visibility::Visible, "test_a.c".parse().unwrap(), vec![test]);
        let suites = Suites::new(vec![suite.unwrap()]).unwrap();
        let tests = Tests {
            dir: &root,
            suites: &suites,
        };
        let judged = judge_tests(
            "judge-test-no-unit",
            JobKind::Final,
            python,
            &files.try_into().unwrap(),
            tests,
            Duration::from_secs(1),
            async |_| Ok(()),
        )
        .await;
        assert_matches!(judged, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }
}
