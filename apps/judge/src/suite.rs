//! What one run of a unit-test suite said, and the test its end charges (ADR-0045)

use std::io;

use content::{Suite, TestName};

use crate::{Verdict, report::shown, sandbox::TESTS};

/// Starts each line of the tests' main, so that a line the student's code prints is not read (ADR-0045)
pub(crate) struct Nonce(String);

impl Nonce {
    /// 128 bits from the system's CSPRNG, as 32 hexadecimal digits
    pub(crate) fn new() -> io::Result<Self> {
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        Ok(Self(format!("{:032x}", u128::from_ne_bytes(random))))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestResult {
    Passed,
    /// The assertion's message, as the framework wrote it, cut to fit a case's row (ADR-0042)
    Failed(String),
    Crashed,
    TimedOut,
    /// Left out: past a failure, a check runs no more hidden test (ADR-0040)
    NotRun,
}

impl TestResult {
    pub fn verdict(&self) -> Verdict {
        match self {
            Self::Passed => Verdict::Passed,
            Self::Failed(_) => Verdict::Failed,
            Self::Crashed => Verdict::Crashed,
            Self::TimedOut => Verdict::TimedOut,
            Self::NotRun => Verdict::NotRun,
        }
    }

    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Failed(message) => Some(message),
            _ => None,
        }
    }
}

/// How a run of the tests' program ended
#[derive(Debug, Clone, Copy)]
pub(crate) enum End {
    Exited,
    TimedOut,
    Stopped,
}

pub(crate) struct RunReader<'a> {
    nonce: &'a Nonce,
    asked: &'a [TestName],
    done: usize,
}

impl<'a> RunReader<'a> {
    pub(crate) fn new(nonce: &'a Nonce, asked: &'a [TestName]) -> Self {
        Self {
            nonce,
            asked,
            done: 0,
        }
    }

    /// The result of a complete line, without its `\n`, gives the running test
    pub(crate) fn line(&mut self, line: &[u8]) -> Option<(&'a TestName, TestResult)> {
        let running = self.asked.get(self.done)?;
        let said = line
            .strip_prefix(self.nonce.as_str().as_bytes())?
            .strip_prefix(b" ")?;
        let result = result_of(&String::from_utf8_lossy(said), running)?;
        self.done += 1;
        Some((running, result))
    }

    /// What the run's end charges to the running test, if one is left:
    /// the tests after it are left for the next run
    pub(crate) fn end(self, end: End) -> Option<(&'a TestName, TestResult)> {
        let charged = match end {
            End::Exited => TestResult::Crashed,
            End::TimedOut => TestResult::TimedOut,
            End::Stopped => return None,
        };
        self.asked.get(self.done).map(|running| (running, charged))
    }
}

// `passed <name>` or `failed <name> <message>`
fn result_of(line: &str, name: &TestName) -> Option<TestResult> {
    let (verdict, rest) = line.split_once(' ')?;
    let (test, message) = rest.split_once(' ').unwrap_or((rest, ""));
    if test != name.as_str() {
        return None;
    }
    match verdict {
        "passed" if message.is_empty() => Some(TestResult::Passed),
        "failed" => Some(TestResult::Failed(shown(message.as_bytes()).0)),
        _ => None,
    }
}

/// One test file's program: the file, then the table of its tests that the pack's `main` runs
pub(crate) fn suite_source(suite: &Suite) -> String {
    let table: String = suite
        .tests()
        .iter()
        .map(|name| format!("    {{\"{name}\", {name}}},\n", name = name.as_str()))
        .collect();
    format!(
        "#include \"pals.h\"\n\
         #include \"{TESTS}/{path}\"\n\
         \n\
         const struct pals_test pals_tests[] = {{\n\
         {table}\
         }};\n\
         const size_t pals_count = sizeof pals_tests / sizeof pals_tests[0];\n",
        path = suite.path()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::Visibility;

    fn asked(names: &[&str]) -> Vec<TestName> {
        names.iter().map(|name| name.parse().unwrap()).collect()
    }

    // What the tests' main writes: one line per test, after the nonce
    fn said(nonce: &Nonce, lines: &[&str]) -> Vec<u8> {
        lines
            .iter()
            .map(|line| format!("{} {line}\n", nonce.as_str()))
            .collect::<String>()
            .into_bytes()
    }

    // A run's output as the sandbox gives it: complete lines, then its end
    fn read(nonce: &Nonce, asked: &[TestName], output: &[u8], end: End) -> Vec<TestResult> {
        let mut reader = RunReader::new(nonce, asked);
        let mut results: Vec<TestResult> = output
            .split_inclusive(|&byte| byte == b'\n')
            .filter_map(|line| line.strip_suffix(b"\n"))
            .filter_map(|line| reader.line(line))
            .map(|(_, result)| result)
            .collect();
        results.extend(reader.end(end).map(|(_, result)| result));
        results
    }

    #[test]
    fn passing_suite_reads_all() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a", "passed test_b"]);
        assert_eq!(
            read(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [TestResult::Passed, TestResult::Passed]
        );
    }

    #[test]
    fn failure_keeps_its_message() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["failed test_a Expected 7 Was 0", "passed test_b"]);
        assert_eq!(
            read(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [
                TestResult::Failed("Expected 7 Was 0".to_string()),
                TestResult::Passed
            ]
        );
    }

    #[test]
    fn crash_charges_running_test() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        let tests = asked(&["test_a", "test_b", "test_c"]);
        assert_eq!(
            read(&nonce, &tests, &output, End::Exited),
            [TestResult::Passed, TestResult::Crashed]
        );
    }

    #[test]
    fn timeout_charges_running_test() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        let tests = asked(&["test_a", "test_b", "test_c"]);
        assert_eq!(
            read(&nonce, &tests, &output, End::TimedOut),
            [TestResult::Passed, TestResult::TimedOut]
        );
    }

    #[test]
    fn crash_before_any_test() {
        let nonce = Nonce::new().unwrap();
        let tests = asked(&["test_a", "test_b"]);
        assert_eq!(
            read(&nonce, &tests, b"", End::Exited),
            [TestResult::Crashed]
        );
    }

    #[test]
    fn exit_after_last_keeps_all() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        assert_eq!(
            read(&nonce, &asked(&["test_a"]), &output, End::TimedOut),
            [TestResult::Passed]
        );
    }

    #[test]
    fn forged_lines_are_ignored() {
        let nonce = Nonce::new().unwrap();
        let other = Nonce::new().unwrap();
        let mut output = b"passed test_a\n".to_vec();
        output.extend(said(&other, &["passed test_a"]));
        output.extend(format!("{}0 passed test_a\n", nonce.as_str()).into_bytes());
        output.extend(format!("x{} passed test_a\n", nonce.as_str()).into_bytes());
        assert_eq!(
            read(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Crashed]
        );
    }

    #[test]
    fn lines_follow_asked_order() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_b", "passed test_a"]);
        assert_eq!(
            read(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [TestResult::Passed, TestResult::Crashed]
        );
    }

    #[test]
    fn student_text_is_ignored() {
        let nonce = Nonce::new().unwrap();
        let mut output = b"hello\n\xff\xfe\n".to_vec();
        output.extend(said(&nonce, &["passed test_a"]));
        output.extend(b"no newline");
        output.extend(said(&nonce, &["failed test_b été"]));
        assert_eq!(
            read(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [TestResult::Passed, TestResult::Crashed]
        );
    }

    #[test]
    fn message_may_be_any_text() {
        let nonce = Nonce::new().unwrap();
        let mut output = format!("{} failed test_a ", nonce.as_str()).into_bytes();
        output.extend(b"Expected 'a\xffb'\n");
        assert_eq!(
            read(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Failed("Expected 'a\u{fffd}b'".to_string())]
        );
    }

    #[test]
    fn message_fits_a_case_row() {
        let nonce = Nonce::new().unwrap();
        let mut output = format!("{} failed test_a a\0b", nonce.as_str()).into_bytes();
        output.extend(vec![b'x'; 1024 * 1024]);
        output.push(b'\n');
        let [TestResult::Failed(message)] =
            &read(&nonce, &asked(&["test_a"]), &output, End::Exited)[..]
        else {
            panic!("not one failure");
        };
        assert!(message.starts_with("a\u{fffd}b"), "{}", &message[..8]);
        assert_eq!(message.len(), 64 * 1024);
    }

    #[test]
    fn result_gives_verdict_and_message() {
        let failed = TestResult::Failed("Expected 7 Was 0".to_string());
        assert_eq!(failed.verdict(), Verdict::Failed);
        assert_eq!(failed.message(), Some("Expected 7 Was 0"));
        for (result, verdict) in [
            (TestResult::Passed, Verdict::Passed),
            (TestResult::Crashed, Verdict::Crashed),
            (TestResult::TimedOut, Verdict::TimedOut),
            (TestResult::NotRun, Verdict::NotRun),
        ] {
            assert_eq!(result.verdict(), verdict);
            assert_eq!(result.message(), None);
        }
    }

    #[test]
    fn unknown_verdict_is_ignored() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["won test_a", "passed test_a extra", "passed"]);
        assert_eq!(
            read(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Crashed]
        );
    }

    #[test]
    fn nothing_asked_reads_nothing() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        assert_eq!(read(&nonce, &[], &output, End::Exited), []);
    }

    #[test]
    fn results_come_line_by_line() {
        let nonce = Nonce::new().unwrap();
        let tests = asked(&["test_a", "test_b"]);
        let mut reader = RunReader::new(&nonce, &tests);
        assert_eq!(reader.line(b"hello"), None);
        let line = format!("{} passed test_a", nonce.as_str());
        assert_eq!(
            reader.line(line.as_bytes()),
            Some((&tests[0], TestResult::Passed))
        );
        assert_eq!(reader.line(line.as_bytes()), None);
        assert_eq!(
            reader.end(End::TimedOut),
            Some((&tests[1], TestResult::TimedOut))
        );
    }

    #[test]
    fn end_after_last_charges_none() {
        let nonce = Nonce::new().unwrap();
        let tests = asked(&["test_a"]);
        let mut reader = RunReader::new(&nonce, &tests);
        let line = format!("{} failed test_a Expected 1", nonce.as_str());
        assert!(reader.line(line.as_bytes()).is_some());
        assert_eq!(reader.end(End::Exited), None);
    }

    #[test]
    fn stopped_run_charges_none() {
        let nonce = Nonce::new().unwrap();
        let tests = asked(&["test_a", "test_b"]);
        let mut reader = RunReader::new(&nonce, &tests);
        let line = format!("{} failed test_a Expected 1", nonce.as_str());
        assert!(reader.line(line.as_bytes()).is_some());
        assert_eq!(reader.end(End::Stopped), None);
    }

    #[test]
    fn nonces_are_random_hex() {
        let (first, second) = (Nonce::new().unwrap(), Nonce::new().unwrap());
        assert_ne!(first.as_str(), second.as_str());
        assert_eq!(first.as_str().len(), 32);
        assert!(first.as_str().bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn suite_lists_its_tests() {
        let file = "test_strutils.c".parse().unwrap();
        let suite = Suite::new(Visibility::Visible, file, asked(&["test_size", "Test_2"])).unwrap();
        assert_eq!(
            suite_source(&suite),
            concat!(
                "#include \"pals.h\"\n",
                "#include \"/tests/visible/test_strutils.c\"\n",
                "\n",
                "const struct pals_test pals_tests[] = {\n",
                "    {\"test_size\", test_size},\n",
                "    {\"Test_2\", Test_2},\n",
                "};\n",
                "const size_t pals_count = sizeof pals_tests / sizeof pals_tests[0];\n",
            )
        );
    }
}
