//! The outputs that the references of an exercise agree on (ADR-0048, D49)

use std::{path::Path, time::Duration};

use content::{Compare, Diagnostics};
use contracts::Id;
use publisher::Failure;

use super::{Reference, case_failure, generate::written, not_built};
use crate::{
    Outcome, Runs, Verdict,
    judging::{Run, outputs},
    stdio::same,
    suite::Nonce,
};

/// Each input's output, or why the references give none
pub(super) async fn expected_outputs(
    exercise: &Path,
    references: &[Reference<'_>],
    inputs: &[&[u8]],
    compare: Compare,
    time: Duration,
) -> Result<Vec<Result<Vec<u8>, Vec<String>>>, Failure> {
    let cases: Vec<Run> = inputs
        .iter()
        .map(|input| Run { args: &[], input })
        .collect();
    let mut unbuilt = Vec::new();
    let mut runs = Vec::new();
    for Reference {
        name,
        pack,
        files,
        runs: judged,
    } in references
    {
        if !matches!(judged, Runs::Cases) {
            continue;
        }
        let container = format!("expected-{}", Nonce::new()?.as_str());
        match outputs(&container, pack, files, &cases, time).await? {
            Ok(outcomes) => runs.push((*name, outcomes)),
            Err(failure) => {
                let solution = exercise.join("solution").join(name.as_str());
                unbuilt.push(not_built(&solution, &failure));
            }
        }
    }
    Diagnostics::check(unbuilt)?;
    let agreed = (0..inputs.len()).map(|position| {
        let outcomes: Vec<_> = runs
            .iter()
            .filter_map(|(name, outcomes)| Some((*name, outcomes.get(position)?)))
            .collect();
        expected(compare, &outcomes).map(<[u8]>::to_vec)
    });
    Ok(agreed.collect())
}

fn expected<'a>(
    compare: Compare,
    outcomes: &[(&Id, &'a Outcome)],
) -> Result<&'a [u8], Vec<String>> {
    let late = case_failure(Verdict::TimedOut);
    let mut found = Vec::new();
    let mut outputs = Vec::new();
    for (name, outcome) in outcomes {
        match written(outcome, late) {
            Ok(output) => outputs.push((name, output)),
            Err(why) => found.push(format!("solution/{}: {why}", name.as_str())),
        }
    }
    if let Some(((first, output), others)) = outputs.split_first() {
        found.extend(
            others
                .iter()
                .filter(|(_, other)| !same(output, other, compare))
                .map(|(other, _)| {
                    format!(
                        "solution/{} and solution/{} disagree",
                        first.as_str(),
                        other.as_str()
                    )
                }),
        );
        if found.is_empty() {
            return Ok(output);
        }
    }
    Err(found)
}

#[cfg(test)]
pub(super) mod tests {
    use std::process::ExitStatus;

    use content::assessment::MAX_CASE_FILE;

    use super::*;

    fn status(code: i32) -> ExitStatus {
        cfg_select! {
            unix => std::os::unix::process::ExitStatusExt::from_raw(code << 8),
            windows => std::os::windows::process::ExitStatusExt::from_raw(code as u32),
        }
    }

    pub(in crate::prove) fn exited(code: i32, stdout: &str) -> Outcome {
        Outcome::Exited {
            status: status(code),
            stdout: stdout.as_bytes().to_vec(),
        }
    }

    fn agreed(outcomes: &[(&str, Outcome)]) -> Result<Vec<u8>, Vec<String>> {
        let ids: Vec<(Id, &Outcome)> = outcomes
            .iter()
            .map(|(name, outcome)| (name.parse().unwrap(), outcome))
            .collect();
        let pairs: Vec<(&Id, &Outcome)> = ids.iter().map(|(id, outcome)| (id, *outcome)).collect();
        expected(Compare::Lines, &pairs).map(<[u8]>::to_vec)
    }

    #[test]
    fn first_output_is_written() {
        let outcomes = [("c", exited(0, "3  \n")), ("python", exited(0, "3\n"))];
        assert_eq!(agreed(&outcomes), Ok(b"3  \n".to_vec()));
    }

    #[test]
    fn disagreement_names_both() {
        let outcomes = [("c", exited(0, "3\n")), ("python", exited(0, "4\n"))];
        let message = "solution/c and solution/python disagree".to_string();
        assert_eq!(agreed(&outcomes), Err(vec![message]));
    }

    #[test]
    fn failing_reference_is_named() {
        let outcomes = [("c", exited(1, "")), ("python", Outcome::TimedOut)];
        let messages = vec![
            "solution/c: crashed".to_string(),
            "solution/python: timed out within half of time_ms".to_string(),
        ];
        assert_eq!(agreed(&outcomes), Err(messages));
    }

    #[test]
    fn cut_output_is_refused() {
        let cut = exited(0, &"3".repeat(MAX_CASE_FILE as usize + 1));
        let message = "solution/c: wrote more than 16 MiB".to_string();
        assert_eq!(agreed(&[("c", cut)]), Err(vec![message]));
    }
}
