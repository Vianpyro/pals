//! The visible cases of an exercise, published for the student to read (ADR-0008)

use std::{io, path::Path};

use contracts::VisibleCase;

pub const CASES: &str = "cases.json";

// In the judge's order, so a case's index is its position in a run
pub fn visible_cases_json(exercise: &Path) -> io::Result<Vec<u8>> {
    let cases = content::visible_cases(&exercise.join("assessment"))?
        .into_iter()
        .enumerate()
        .map(|(position, case)| {
            let text = |bytes: Vec<u8>| {
                String::from_utf8(bytes).map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "{}: visible case {position} is not UTF-8",
                            exercise.display()
                        ),
                    )
                })
            };
            Ok(VisibleCase {
                input: text(case.input)?,
                expected: text(case.expected)?,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    serde_json::to_vec(&cases).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, temp_dir};
    use std::fs;

    fn exercise_with(name: &str, files: &[(&str, &[u8])]) -> std::path::PathBuf {
        let exercise = temp_dir(name);
        for (file, bytes) in files {
            let path = exercise.join("assessment").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        exercise
    }

    #[test]
    fn only_visible_cases_are_published() {
        let exercise = exercise_with(
            "cases-visible",
            &[
                ("visible/1.in", b"3 5\n"),
                ("visible/1.out", b"8\n"),
                ("hidden/2.in", b"secret"),
                ("hidden/2.out", b"answer"),
            ],
        );
        assert_eq!(
            visible_cases_json(&exercise).unwrap(),
            br#"[{"input":"3 5\n","expected":"8\n"}]"#
        );
    }

    #[test]
    fn exercise_without_visible_case() {
        let exercise = exercise_with("cases-none", &[("choice.toml", b"")]);
        assert_eq!(visible_cases_json(&exercise).unwrap(), b"[]");
    }

    #[test]
    fn binary_case_is_refused() {
        let exercise = exercise_with(
            "cases-binary",
            &[("visible/1.in", b"\xff"), ("visible/1.out", b"")],
        );
        assert_invalid(visible_cases_json(&exercise));
    }

    #[test]
    fn case_without_output_is_refused() {
        let exercise = exercise_with("cases-unpaired", &[("visible/1.in", b"1")]);
        assert!(visible_cases_json(&exercise).is_err());
    }
}
