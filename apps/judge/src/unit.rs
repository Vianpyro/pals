//! Submissions run on every unit test of an exercise, one program per suite (ADR-0045)

use std::{fs::File, io, io::Write, path::Path, time::Duration};

use content::{Suite, TestName, Visibility};
use contracts::Files;

use crate::{
    Build, BuildFailure, JobKind, Pack, Submission, UnitRunner,
    judging::COMPILE_TIMEOUT,
    sandbox::{BUILD, Progress, Step, build_in_sandbox, run_suite_in_sandbox},
    suite::{Nonce, RunReader, TestResult, suite_source},
};

/// A pack's unit tests in an exercise: its `assessment/<pack>/`, and its suites in published order
#[derive(Clone, Copy)]
pub struct Tests<'a> {
    pub dir: &'a Path,
    pub suites: &'a [Suite],
}

#[derive(Debug)]
pub enum Tested {
    /// Every test judged, in published order
    Ran {
        build: Build,
        results: Vec<TestResult>,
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
    report: impl AsyncFnMut(i32, &TestResult) -> io::Result<()>,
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
    let step = Step::Compile;
    let build = match build_in_sandbox(
        &container,
        pack,
        &submission,
        step,
        &command,
        COMPILE_TIMEOUT,
    )
    .await?
    {
        Ok(build) => build,
        Err(failure) => return Ok(Tested::NotBuilt(failure)),
    };
    let programs = match link(name, pack, unit, &submission, tests).await? {
        Ok(programs) => programs,
        Err(failure) => return Ok(Tested::NotBuilt(failure)),
    };

    let mut runs = Runs {
        name,
        kind,
        pack,
        unit,
        submission: &submission,
        timeout,
        results: Vec::new(),
        report,
    };
    for (suite, program) in tests.suites.iter().zip(&programs) {
        runs.suite(suite, program).await?;
    }
    Ok(Tested::Ran {
        build,
        results: runs.results,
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
    let mut programs = Vec::with_capacity(tests.suites.len());
    for (index, suite) in tests.suites.iter().enumerate() {
        let source = format!("suite-{index}.c");
        // Never through a file the sandbox left in the build
        File::create_new(submission.build().join(&source))?
            .write_all(suite_source(suite).as_bytes())?;
        let program = format!("{BUILD}/suite-{index}");
        let command = unit.link_command(&format!("{BUILD}/{source}"), &program);
        let container = format!("{name}-link-{index}");
        // Whatever the linker says beyond the shown errors quotes the tests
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
    results: Vec<TestResult>,
    report: R,
}

impl<R: AsyncFnMut(i32, &TestResult) -> io::Result<()>> Runs<'_, R> {
    /// A suite's tests, run again without those done after a crash or a timeout (ADR-0033)
    async fn suite(&mut self, suite: &Suite, program: &str) -> io::Result<()> {
        let visibility = suite.visibility();
        let mut left = suite.tests();
        while !left.is_empty() {
            if self.stops(visibility) {
                self.results.extend(left.iter().map(|_| TestResult::NotRun));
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
                .results
                .iter()
                .any(|result| *result != TestResult::Passed)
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
        let before = self.results.len();
        let end = run_suite_in_sandbox(
            &container,
            pack,
            submission,
            &command,
            &nonce,
            timeout,
            async |line: &[u8]| {
                let Some(result) = reader.line(line) else {
                    return Ok(Progress::Unchanged);
                };
                self.record(visibility, result).await?;
                Ok(if self.stops(visibility) {
                    Progress::Enough
                } else {
                    Progress::TestEnded
                })
            },
        )
        .await?;
        if let Some(result) = reader.end(end) {
            self.record(visibility, result).await?;
        }
        Ok(self.results.len() - before)
    }

    /// A visible test is reported as soon as it ends (ADR-0030)
    async fn record(&mut self, visibility: Visibility, result: TestResult) -> io::Result<()> {
        if self.kind.reports(visibility) {
            let position = i32::try_from(self.results.len()).map_err(io::Error::other)?;
            (self.report)(position, &result).await?;
        }
        self.results.push(result);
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
        let tests = Tests {
            dir: &root,
            suites: &[],
        };
        let judged = judge_tests(
            "judge-test-no-unit",
            JobKind::Final,
            python,
            &files.try_into().unwrap(),
            tests,
            Duration::from_secs(1),
            async |_, _: &TestResult| Ok(()),
        )
        .await;
        assert_matches!(judged, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }
}
