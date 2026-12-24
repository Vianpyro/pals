//! The cases of an exercise, whose visible ones are published for the student to read (ADR-0008)

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use content::{
    Code, Suites, Visibility,
    assessment::{Case, Data, Generated, Source, read_assessment},
};
use contracts::{Id, VisibleCase};

use crate::{DataDigest, Failure, proof::CHANGED};

/// A visible case of validated content, whose generated data only a proof brings
#[derive(Debug)]
pub(crate) enum Visible {
    Written(VisibleCase),
    Generated { name: Id, title: Option<String> },
}

impl Visible {
    /// The case as published, with generated data only if they are the ones proven
    pub(crate) fn published(
        &self,
        exercise: &Id,
        proven: &BTreeMap<Id, DataDigest>,
        generated: &Generated,
    ) -> Result<VisibleCase, Failure> {
        let (name, title) = match self {
            Self::Written(case) => return Ok(case.clone()),
            Self::Generated { name, title } => (name, title),
        };
        let data = generated.read(exercise, name)?;
        let files = generated.files(exercise, name);
        if proven.get(name) != Some(&DataDigest::of(&data)) {
            return Err(Failure::invalid(&files[0], CHANGED));
        }
        visible_case(title.clone(), &files, data)
    }
}

// In the judge's order, so a case's index is its position in a run
pub(crate) fn visible_cases(
    exercise: &Path,
    cases: Vec<(Visibility, Case)>,
) -> Result<Vec<Visible>, Failure> {
    let dir = exercise.join("assessment").join(Visibility::Visible.dir());
    cases
        .into_iter()
        .filter(|(visibility, _)| *visibility == Visibility::Visible)
        .map(|(_, case)| {
            let title = case.title.map(String::from);
            let name = case.name;
            match case.data {
                Source::Generated(_) => Ok(Visible::Generated { name, title }),
                Source::Written(data) => {
                    let files = ["in", "out"]
                        .map(|extension| dir.join(format!("{}.{extension}", name.as_str())));
                    visible_case(title, &files, data).map(Visible::Written)
                }
            }
        })
        .collect()
}

fn visible_case(
    title: Option<String>,
    [input, expected]: &[PathBuf; 2],
    data: Data,
) -> Result<VisibleCase, Failure> {
    Ok(VisibleCase {
        title,
        input: text(input, data.input)?,
        expected: text(expected, data.expected)?,
    })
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
    use super::*;
    use crate::{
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
        let nothing = Generated::at(Path::new("nothing-generated"));
        let cases: Vec<_> = read_exercise(&exercise, None)?
            .visible
            .iter()
            .map(|case| case.published(&"sum".parse().unwrap(), &BTreeMap::new(), &nothing))
            .collect::<Result<_, _>>()?;
        Ok(serde_json::to_string(&cases).unwrap())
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
