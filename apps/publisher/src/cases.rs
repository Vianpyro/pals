//! The visible cases of an exercise, published for the student to read (ADR-0008)

use std::{collections::BTreeMap, io, path::Path};

use content::{
    Family, Suites, Visibility,
    assessment::{Case, read_assessment},
    read_manifest,
};
use contracts::{Id, VisibleCase};

// In the judge's order, so a case's index is its position in a run
pub fn visible_cases_json(exercise: &Path, suites: &BTreeMap<Id, Suites>) -> io::Result<Vec<u8>> {
    let dir = exercise.join("assessment").join(Visibility::Visible.dir());
    let cases = visible_cases(exercise, suites)?
        .into_iter()
        .map(|case| {
            let name = case.name.as_str();
            Ok(VisibleCase {
                title: case.title.map(String::from),
                input: text(&dir.join(format!("{name}.in")), case.input)?,
                expected: text(&dir.join(format!("{name}.out")), case.expected)?,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    serde_json::to_vec(&cases).map_err(io::Error::other)
}

fn visible_cases(exercise: &Path, suites: &BTreeMap<Id, Suites>) -> io::Result<Vec<Case>> {
    let assessment = exercise.join("assessment");
    if assessment.join("choice.toml").try_exists()? {
        return Ok(Vec::new());
    }
    let Family::Code(code) = read_manifest(exercise)?.family;
    if !suites.is_empty() && !declares_cases(&assessment)? {
        return Ok(Vec::new());
    }
    Ok(read_assessment(exercise, code.visible_cases)?
        .into_cases()
        .into_iter()
        .filter(|(visibility, _)| *visibility == Visibility::Visible)
        .map(|(_, case)| case)
        .collect())
}

fn declares_cases(assessment: &Path) -> io::Result<bool> {
    let visible = assessment.join(Visibility::Visible.dir()).try_exists()?;
    let hidden = assessment.join(Visibility::Hidden.dir()).try_exists()?;
    Ok(visible || hidden)
}

fn text(file: &Path, bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: not UTF-8", file.display()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures::{assert_invalid, temp_dir},
        unit_suites,
    };
    use std::fs;

    type Files<'a> = &'a [(&'a str, &'a [u8])];

    const GRADED: (&str, &[u8]) = (
        "exercise.toml",
        b"title = \"Sum\"\n[code]\nvisible_cases = \"graded\"\n",
    );
    const UNIT_TEST: (&str, &[u8]) = (
        "assessment/c/visible/test_sum.c",
        b"void test_sum(void) {}\n",
    );

    fn published(name: &str, files: Files) -> io::Result<String> {
        let exercise = temp_dir(name);
        for (file, bytes) in files {
            let path = exercise.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let json = visible_cases_json(&exercise, &unit_suites(&exercise).unwrap())?;
        Ok(String::from_utf8(json).unwrap())
    }

    #[test]
    fn visible_cases_keep_list_order() {
        let visible = b"[[case]]\nname = \"b\"\ntitle = \"B\"\n[[case]]\nname = \"a\"\n";
        let json = published(
            "cases-visible",
            &[
                GRADED,
                ("assessment/visible/cases.toml", visible),
                ("assessment/visible/b.in", b"3 5\n"),
                ("assessment/visible/b.out", b"8\n"),
                ("assessment/visible/a.in", b"1 1\n"),
                ("assessment/visible/a.out", b"2\n"),
                (
                    "assessment/hidden/cases.toml",
                    b"[[case]]\nname = \"c\"\ntitle = \"C\"\n",
                ),
                ("assessment/hidden/c.in", b"secret"),
                ("assessment/hidden/c.out", b"answer"),
            ],
        );
        assert_eq!(
            json.unwrap(),
            r#"[{"title":"B","input":"3 5\n","expected":"8\n"},{"title":null,"input":"1 1\n","expected":"2\n"}]"#
        );
    }

    #[test]
    fn choice_item_has_no_case() {
        let json = published("cases-choice", &[("assessment/choice.toml", b"")]);
        assert_eq!(json.unwrap(), "[]");
    }

    #[test]
    fn unit_tests_need_no_case() {
        let json = published("cases-unit", &[GRADED, UNIT_TEST]);
        assert_eq!(json.unwrap(), "[]");
    }

    #[test]
    fn unit_tests_need_a_manifest() {
        assert_invalid(published("cases-unit-manifest", &[UNIT_TEST]));
    }

    #[test]
    fn cases_beside_unit_tests_checked() {
        let files = &[GRADED, UNIT_TEST, ("assessment/hidden/1.in", b"1")];
        assert_invalid(published("cases-unit-numbered", files));
    }

    #[test]
    fn untested_exercise_is_refused() {
        assert_invalid(published("cases-none", &[GRADED]));
    }

    #[test]
    fn binary_case_is_refused() {
        let error = published(
            "cases-binary",
            &[
                GRADED,
                (
                    "assessment/visible/cases.toml",
                    b"[[case]]\nname = \"raw\"\ntitle = \"Raw\"\n",
                ),
                ("assessment/visible/raw.in", b"1"),
                ("assessment/visible/raw.out", b"\xff"),
            ],
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("raw.out"), "{error}");
    }
}
