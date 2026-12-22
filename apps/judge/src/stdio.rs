//! Standard I/O case outcome (ADR-0013, ADR-0018)

use content::{Compare, Tolerance};

use crate::{Outcome, Verdict};

pub fn case_verdict(outcome: &Outcome, expected: &[u8], compare: Compare) -> Verdict {
    match outcome {
        Outcome::TimedOut => Verdict::TimedOut,
        Outcome::Exited { status, .. } if !status.success() => Verdict::Crashed,
        Outcome::Exited { stdout, .. } if same(expected, stdout, compare) => Verdict::Passed,
        Outcome::Exited { stdout, .. }
            if matches!(compare, Compare::Lines) && same(expected, stdout, Compare::Tokens) =>
        {
            Verdict::WrongFormat
        }
        Outcome::Exited { .. } => Verdict::WrongAnswer,
    }
}

pub(crate) fn same(expected: &[u8], actual: &[u8], compare: Compare) -> bool {
    match compare {
        Compare::Lines => lines(expected).eq(lines(actual)),
        Compare::Tokens => tokens(expected).eq(tokens(actual)),
        Compare::UnorderedLines => sorted(lines(expected)) == sorted(lines(actual)),
        Compare::Real(tolerance) => {
            let expected: Vec<_> = tokens(expected).collect();
            let actual: Vec<_> = tokens(actual).collect();
            expected.len() == actual.len()
                && expected
                    .iter()
                    .zip(actual)
                    .all(|(expected, actual)| close(tolerance, expected, actual))
        }
    }
}

fn lines(output: &[u8]) -> impl Iterator<Item = &[u8]> {
    output
        .trim_ascii_end()
        .split(|&byte| byte == b'\n')
        .map(<[u8]>::trim_ascii_end)
}

fn tokens(output: &[u8]) -> impl Iterator<Item = &[u8]> {
    output
        .split(u8::is_ascii_whitespace)
        .filter(|token| !token.is_empty())
}

fn sorted<'a>(lines: impl Iterator<Item = &'a [u8]>) -> Vec<&'a [u8]> {
    let mut lines: Vec<_> = lines.collect();
    lines.sort_unstable();
    lines
}

fn close(tolerance: Tolerance, expected: &[u8], actual: &[u8]) -> bool {
    expected == actual
        || matches!((number(expected), number(actual)), (Some(e), Some(a)) if tolerance.holds(e, a))
}

fn number(token: &[u8]) -> Option<f64> {
    let rest = digits(signed(token))?;
    let rest = match rest.strip_prefix(b".") {
        Some(fraction) => digits(fraction)?,
        None => rest,
    };
    let rest = match rest.strip_prefix(b"e").or_else(|| rest.strip_prefix(b"E")) {
        Some(exponent) => digits(signed(exponent))?,
        None => rest,
    };
    if !rest.is_empty() {
        return None;
    }
    str::from_utf8(token).ok()?.parse().ok()
}

fn signed(text: &[u8]) -> &[u8] {
    text.strip_prefix(b"+")
        .or_else(|| text.strip_prefix(b"-"))
        .unwrap_or(text)
}

/// What follows one digit or more
fn digits(text: &[u8]) -> Option<&[u8]> {
    let end = text
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| &text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::ExitStatus;

    fn failure() -> ExitStatus {
        cfg_select! {
            unix => std::os::unix::process::ExitStatusExt::from_raw(1 << 8),
            windows => std::os::windows::process::ExitStatusExt::from_raw(1),
        }
    }

    fn exited(status: ExitStatus, stdout: &[u8]) -> Outcome {
        Outcome::Exited {
            status,
            stdout: stdout.to_vec(),
        }
    }

    #[test]
    fn right_output_passes() {
        let outcome = exited(ExitStatus::default(), b"1\n");
        assert_eq!(
            case_verdict(&outcome, b"1\n", Compare::Lines),
            Verdict::Passed
        );
    }

    #[test]
    fn wrong_input_is_a_wrong_answer() {
        let outcome = exited(ExitStatus::default(), b"2\n");
        assert_eq!(
            case_verdict(&outcome, b"1\n", Compare::Lines),
            Verdict::WrongAnswer
        );
    }

    #[test]
    fn failure_with_right_output_is_a_crash() {
        let outcome = exited(failure(), b"1\n");
        assert_eq!(
            case_verdict(&outcome, b"1\n", Compare::Lines),
            Verdict::Crashed
        );
    }

    #[test]
    fn timeout_is_timed_out() {
        assert_eq!(
            case_verdict(&Outcome::TimedOut, b"1\n", Compare::Lines),
            Verdict::TimedOut
        );
    }

    #[test]
    fn identical_outputs_match() {
        assert!(same(b"1\n", b"1\n", Compare::Lines));
    }

    #[test]
    fn missing_final_newline_matches() {
        assert!(same(b"1\n", b"1", Compare::Lines));
    }

    #[test]
    fn crlf_matches_lf() {
        assert!(same(b"1\r\n2\r\n", b"1\n2\n", Compare::Lines));
    }

    #[test]
    fn trailing_spaces_match() {
        assert!(same(b"1 2\n", b"1 2  \t\n", Compare::Lines));
    }

    #[test]
    fn trailing_blank_lines_match() {
        assert!(same(b"1\n", b"1\n\n \n", Compare::Lines));
    }

    #[test]
    fn blank_output_matches_empty() {
        assert!(same(b"", b" \n\n", Compare::Lines));
    }

    #[test]
    fn wrong_value_differs() {
        assert!(!same(b"1\n", b"2\n", Compare::Lines));
    }

    #[test]
    fn extra_line_differs() {
        assert!(!same(b"1\n", b"1\n2\n", Compare::Lines));
    }

    #[test]
    fn missing_line_differs() {
        assert!(!same(b"1\n2\n", b"1\n", Compare::Lines));
    }

    #[test]
    fn leading_space_differs() {
        assert!(!same(b"1\n", b" 1\n", Compare::Lines));
    }

    #[test]
    fn inner_blank_line_differs() {
        assert!(!same(b"1\n2\n", b"1\n\n2\n", Compare::Lines));
    }

    #[derive(serde::Deserialize)]
    struct Vector {
        compare: Compare,
        expected: String,
        actual: String,
        verdict: Verdict,
    }

    #[test]
    fn shared_vectors_hold() {
        let vectors: Vec<Vector> =
            serde_json::from_str(include_str!("../tests/compare.json")).unwrap();
        for vector in vectors {
            let (expected, actual) = (vector.expected.as_bytes(), vector.actual.as_bytes());
            let found = case_verdict(
                &exited(ExitStatus::default(), actual),
                expected,
                vector.compare,
            );
            assert_eq!(
                found, vector.verdict,
                "{:?} {expected:?} {actual:?}",
                vector.compare
            );
        }
    }
}
