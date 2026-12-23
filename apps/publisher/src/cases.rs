//! The cases of an exercise, whose visible ones are published for the student to read (ADR-0008)

use std::{collections::BTreeMap, io, path::Path};

use content::{
    Code, Suites, Visibility,
    assessment::{Case, read_assessment},
};
use contracts::{Id, VisibleCase};

use crate::Failure;

// In the judge's order, so a case's index is its position in a run
pub(crate) fn visible_cases(
    exercise: &Path,
    cases: Vec<(Visibility, Case)>,
) -> Result<Vec<VisibleCase>, Failure> {
    let dir = exercise.join("assessment").join(Visibility::Visible.dir());
    cases
        .into_iter()
        .filter(|(visibility, _)| *visibility == Visibility::Visible)
        .map(|(_, case)| {
            let Case { name, title, data } = case.resolve(|name| {
                let message = format!("{}: a generated case: not yet supported", name.as_str());
                Err(Failure::invalid(&dir.join("cases.toml"), message))
            })?;
            let name = name.as_str();
            Ok(VisibleCase {
                title: title.map(String::from),
                input: text(&dir.join(format!("{name}.in")), data.input)?,
                expected: text(&dir.join(format!("{name}.out")), data.expected)?,
            })
        })
        .collect()
}

/// Every case, or none for an exercise of choices or unit tests
pub(crate) fn cases(
    exercise: &Path,
    code: &Code,
    suites: &BTreeMap<Id, Suites>,
) -> Result<Vec<(Visibility, Case)>, Failure> {
    let assessment = exercise.join("assessment");
    if assessment.join("choice.toml").try_exists()? {
        return Ok(Vec::new());
    }
    if !suites.is_empty() && !declares_cases(&assessment)? {
        return Ok(Vec::new());
    }
    Ok(read_assessment(exercise, code.visible_cases)?.into_cases())
}

fn declares_cases(assessment: &Path) -> io::Result<bool> {
    let visible = assessment.join(Visibility::Visible.dir()).try_exists()?;
    let hidden = assessment.join(Visibility::Hidden.dir()).try_exists()?;
    Ok(visible || hidden)
}

fn text(file: &Path, bytes: Vec<u8>) -> Result<String, Failure> {
    String::from_utf8(bytes).map_err(|_| Failure::invalid(file, "not UTF-8"))
}

#[cfg(test)]
mod tests {
    use crate::{
        Failure,
        fixtures::{assert_invalid, temp_dir},
        read_exercise,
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

    fn published(name: &str, files: Files) -> Result<String, Failure> {
        let exercise = temp_dir(name);
        for (file, bytes) in files {
            let path = exercise.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        fs::write(exercise.join("statement.md"), "").unwrap();
        fs::create_dir_all(exercise.join("solution/c")).unwrap();
        fs::write(exercise.join("solution/c/main.c"), "int main(void) {}\n").unwrap();
        let json = serde_json::to_string(&read_exercise(&exercise)?.visible).unwrap();
        Ok(json)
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

    const GENERATED: &[u8] = b"[[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n";
    const BIG: (&str, &[u8]) = ("generators/big/python/main.py", b"print(1)\n");

    #[test]
    fn generated_hidden_not_published() {
        let files = &[GRADED, BIG, ("assessment/hidden/cases.toml", GENERATED)];
        assert_eq!(published("cases-generated", files).unwrap(), "[]");
    }

    #[test]
    fn generated_visible_unsupported() {
        let files = &[GRADED, BIG, ("assessment/visible/cases.toml", GENERATED)];
        let found = assert_invalid(published("cases-generated-visible", files));
        let [found] = found.as_slice() else {
            panic!("expected one diagnostic, got {found}");
        };
        assert!(found.file.ends_with("assessment/visible/cases.toml"));
        assert_eq!(found.message, "large: a generated case: not yet supported");
    }

    #[test]
    fn choice_item_has_no_case() {
        let json = published("cases-choice", &[GRADED, ("assessment/choice.toml", b"")]);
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
        let found = assert_invalid(published(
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
        ));
        assert!(found.as_slice()[0].file.ends_with("raw.out"), "{found}");
    }
}
