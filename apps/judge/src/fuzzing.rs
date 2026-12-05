//! What the fuzz targets of fuzz/ call: the judge's readers of what a student's code prints, each
//! checked against the property its caller relies on. Built only by cargo fuzz (`cfg(fuzzing)`).

use std::sync::LazyLock;

use content::TestName;

use crate::{
    pack::{Pack, UnitRunner},
    suite::{End, Nonce, RunReader, TestResult},
};

/// A run of `tests` tests, cut into lines as the sandbox does: a result comes only from the line
/// the tests' main wrote for the running test (ADR-0045). Each printed line is built from its
/// shape (the nonce or not, a verdict or not, an asked test's name or not), then its own bytes:
/// the fuzzer reaches lines that are nearly right without having to guess the nonce or a name.
pub fn read_run(tests: u8, printed: &[(u8, Vec<u8>)], end: u8) {
    let asked: Vec<TestName> = (0..tests % 8)
        .filter_map(|test| format!("test_{test}").parse().ok())
        .collect();
    let Ok(nonce) = Nonce::new() else {
        return;
    };
    let mut output = Vec::new();
    for (shape, bytes) in printed {
        if shape & 1 != 0 {
            output.extend(nonce.as_str().as_bytes());
            output.push(b' ');
        }
        match shape >> 1 & 3 {
            1 => output.extend(b"passed "),
            2 => output.extend(b"failed "),
            _ => {}
        }
        if let Some(name) = asked.get(usize::from(shape >> 3)) {
            output.extend(name.as_str().as_bytes());
        }
        output.extend(bytes);
        output.push(b'\n');
    }

    let mut reader = RunReader::new(&nonce, &asked);
    let mut done = 0;
    let lines = output
        .split_inclusive(|&byte| byte == b'\n')
        .filter_map(|line| line.strip_suffix(b"\n"));
    for line in lines {
        let Some((name, result)) = reader.line(line) else {
            continue;
        };
        assert_eq!(Some(name), asked.get(done), "{result:?}");
        // A NUL cannot be stored in a case's row
        let said = String::from_utf8_lossy(line).replace('\0', "\u{FFFD}");
        let written = format!("{} {}", nonce.as_str(), verdict(&result, name.as_str()));
        assert!(
            said == written || said == format!("{written} "),
            "{said:?} gave {result:?}"
        );
        done += 1;
    }

    let end = match end % 3 {
        0 => End::Exited,
        1 => End::TimedOut,
        _ => End::Stopped,
    };
    let charged = reader.end(end);
    assert!(done + usize::from(charged.is_some()) <= asked.len());
}

fn verdict(result: &TestResult, name: &str) -> String {
    match result {
        TestResult::Passed => format!("passed {name}"),
        TestResult::Failed(message) if message.is_empty() => format!("failed {name}"),
        TestResult::Failed(message) => format!("failed {name} {message}"),
        other => panic!("a line gave {other:?}"),
    }
}

static C_UNIT: LazyLock<UnitRunner> = LazyLock::new(|| {
    match toml::from_str::<Pack>(include_str!("../../../packs/languages/c/pack.toml")) {
        Ok(Pack {
            unit: Some(unit), ..
        }) => unit,
        other => panic!("the C pack has no unit runner: {other:?}"),
    }
});

/// A linker's diagnostics name the hidden tests' own code: each line shown to the student is one
/// known error and the single word after it, shown once
pub fn show_diagnostics(diagnostics: &[u8]) {
    let shown = String::from_utf8_lossy(&C_UNIT.shown(diagnostics)).into_owned();
    let lines: Vec<&str> = shown.split('\n').filter(|line| !line.is_empty()).collect();
    for (index, line) in lines.iter().enumerate() {
        let word = C_UNIT
            .link_errors
            .iter()
            .find_map(|marker| line.strip_prefix(marker.as_str()));
        assert!(
            word.is_some_and(|word| !word.contains(char::is_whitespace)),
            "{line:?} shown"
        );
        assert!(!lines[..index].contains(line), "{line:?} shown twice");
    }
}
