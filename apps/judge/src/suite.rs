//! What one run of a unit-test suite said, and the test its end charges (ADR-0045)

use std::io;

use contracts::FilePath;

/// Where the compilation sandbox mounts the pack's tests of the exercise (ADR-0045)
const TESTS: &str = "/tests";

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
pub(crate) enum TestResult {
    Passed,
    /// The assertion's message, as the framework wrote it
    Failed(String),
    Crashed,
    TimedOut,
}

/// How a run of the tests' program ended
#[derive(Debug, Clone, Copy)]
pub(crate) enum End {
    Exited,
    TimedOut,
}

/// The results of `asked`, in order, up to the test the run ended in, which `end` charges:
/// the tests after it are left for the next run
pub(crate) fn read_run(
    nonce: &Nonce,
    asked: &[String],
    output: &[u8],
    end: End,
) -> Vec<TestResult> {
    // A line cut by the end of the run is not one the main finished writing
    let mut lines = output
        .split_inclusive(|&byte| byte == b'\n')
        .filter_map(|line| line.strip_suffix(b"\n"))
        .map(String::from_utf8_lossy);

    let mut results = Vec::with_capacity(asked.len());
    for name in asked {
        let said = lines.by_ref().find_map(|line| {
            let line = line.strip_prefix(nonce.as_str())?.strip_prefix(' ')?;
            result_of(line, name)
        });
        match said {
            Some(result) => results.push(result),
            None => {
                results.push(match end {
                    End::Exited => TestResult::Crashed,
                    End::TimedOut => TestResult::TimedOut,
                });
                break;
            }
        }
    }
    results
}

// `passed <name>` or `failed <name> <message>`
fn result_of(line: &str, name: &str) -> Option<TestResult> {
    let (verdict, rest) = line.split_once(' ')?;
    let (test, message) = rest.split_once(' ').unwrap_or((rest, ""));
    if test != name {
        return None;
    }
    match verdict {
        "passed" if message.is_empty() => Some(TestResult::Passed),
        "failed" => Some(TestResult::Failed(message.to_string())),
        _ => None,
    }
}

/// One test file's program: the file, then the table of its tests that the pack's `main` runs;
/// `None` without a test, or when a name is not a C identifier and so could write code
pub(crate) fn suite_source(file: &FilePath, tests: &[String]) -> Option<String> {
    (!tests.is_empty() && tests.iter().all(|name| is_identifier(name))).then_some(())?;
    let table: String = tests
        .iter()
        .map(|name| format!("    {{\"{name}\", {name}}},\n"))
        .collect();
    Some(format!(
        "#include \"pals.h\"\n\
         #include \"{TESTS}/{file}\"\n\
         \n\
         const struct pals_test pals_tests[] = {{\n\
         {table}\
         }};\n\
         const size_t pals_count = sizeof pals_tests / sizeof pals_tests[0];\n",
        file = file.as_str()
    ))
}

fn is_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    // What the tests' main writes: one line per test, after the nonce
    fn said(nonce: &Nonce, lines: &[&str]) -> Vec<u8> {
        lines
            .iter()
            .map(|line| format!("{} {line}\n", nonce.as_str()))
            .collect::<String>()
            .into_bytes()
    }

    #[test]
    fn passing_suite_reads_all() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a", "passed test_b"]);
        assert_eq!(
            read_run(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [TestResult::Passed, TestResult::Passed]
        );
    }

    #[test]
    fn failure_keeps_its_message() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["failed test_a Expected 7 Was 0", "passed test_b"]);
        assert_eq!(
            read_run(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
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
            read_run(&nonce, &tests, &output, End::Exited),
            [TestResult::Passed, TestResult::Crashed]
        );
    }

    #[test]
    fn timeout_charges_running_test() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        let tests = asked(&["test_a", "test_b", "test_c"]);
        assert_eq!(
            read_run(&nonce, &tests, &output, End::TimedOut),
            [TestResult::Passed, TestResult::TimedOut]
        );
    }

    #[test]
    fn crash_before_any_test() {
        let nonce = Nonce::new().unwrap();
        let tests = asked(&["test_a", "test_b"]);
        assert_eq!(
            read_run(&nonce, &tests, b"", End::Exited),
            [TestResult::Crashed]
        );
    }

    #[test]
    fn exit_after_last_keeps_all() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        assert_eq!(
            read_run(&nonce, &asked(&["test_a"]), &output, End::TimedOut),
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
            read_run(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Crashed]
        );
    }

    #[test]
    fn lines_follow_asked_order() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_b", "passed test_a"]);
        assert_eq!(
            read_run(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [TestResult::Passed, TestResult::Crashed]
        );
    }

    #[test]
    fn partial_line_is_ignored() {
        let nonce = Nonce::new().unwrap();
        let mut output = said(&nonce, &["passed test_a"]);
        output.pop();
        assert_eq!(
            read_run(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Crashed]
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
            read_run(&nonce, &asked(&["test_a", "test_b"]), &output, End::Exited),
            [TestResult::Passed, TestResult::Crashed]
        );
    }

    #[test]
    fn message_may_be_any_text() {
        let nonce = Nonce::new().unwrap();
        let mut output = format!("{} failed test_a ", nonce.as_str()).into_bytes();
        output.extend(b"Expected 'a\xffb'\n");
        assert_eq!(
            read_run(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Failed("Expected 'a\u{fffd}b'".to_string())]
        );
    }

    #[test]
    fn unknown_verdict_is_ignored() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["won test_a", "passed test_a extra", "passed"]);
        assert_eq!(
            read_run(&nonce, &asked(&["test_a"]), &output, End::Exited),
            [TestResult::Crashed]
        );
    }

    #[test]
    fn nothing_asked_reads_nothing() {
        let nonce = Nonce::new().unwrap();
        let output = said(&nonce, &["passed test_a"]);
        assert_eq!(read_run(&nonce, &[], &output, End::Exited), []);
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
        let file = "visible/test_strutils.c".parse().unwrap();
        let tests = asked(&["test_size", "Test_2"]);
        assert_eq!(
            suite_source(&file, &tests).unwrap(),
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

    #[test]
    fn suite_refuses_bad_names() {
        let file = "hidden/test_x.c".parse().unwrap();
        for name in ["", "2nd", "a b", "x\", 0}; int main(void) {", "t\u{e9}st"] {
            assert_eq!(
                suite_source(&file, &asked(&["test_a", name])),
                None,
                "{name:?}"
            );
        }
        assert_eq!(suite_source(&file, &[]), None);
    }
}
