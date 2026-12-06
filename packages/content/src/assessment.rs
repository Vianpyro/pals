//! The cases of a code exercise, as its `assessment/` declares them (ADR-0033, ADR-0048)

mod list;

use std::{collections::BTreeSet, num::NonZeroU32, path::Path};

use contracts::Id;
use toml::Spanned;

use crate::{
    Visibility, VisibleCases,
    diagnostics::{Diagnostic, Diagnostics},
    title::Title,
};
use list::{CaseList, Listed};

#[derive(Debug, PartialEq, Eq)]
pub enum Assessment {
    /// Visible cases weigh nothing; a hidden case validates each one
    Examples {
        examples: Vec<Case>,
        hidden: Scored,
    },
    Graded {
        visible: Scored,
        hidden: Scored,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Case {
    pub name: Id,
    pub title: Title,
    pub input: Vec<u8>,
    pub expected: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Scored {
    pub cases: Vec<ScoredCase>,
    pub groups: Vec<Group>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ScoredCase {
    pub case: Case,
    pub score: Score,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Score {
    Weight(NonZeroU32),
    /// All or nothing: only the group's weight counts
    Group(Id),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub name: Id,
    pub weight: NonZeroU32,
}

pub fn read_assessment(exercise: &Path, mode: VisibleCases) -> Result<Assessment, Diagnostics> {
    let dir = exercise.join("assessment");
    let mut found = Vec::new();
    let visible = CaseList::read(&dir.join(Visibility::Visible.dir()), &mut found);
    let hidden = CaseList::read(&dir.join(Visibility::Hidden.dir()), &mut found);
    Diagnostics::check(found)?;

    let mut found = Vec::new();
    if visible.cases.is_empty() && hidden.cases.is_empty() {
        found.push(Diagnostic::file(
            &dir,
            "no case: expected `visible/` or `hidden/`",
        ));
    }
    unique(&visible, &hidden, &mut found);
    let assessment = match mode {
        VisibleCases::Examples => Assessment::Examples {
            examples: visible.cases.into_iter().map(Listed::into_case).collect(),
            hidden: scored(hidden, &mut found),
        },
        VisibleCases::Graded => Assessment::Graded {
            visible: scored(visible, &mut found),
            hidden: scored(hidden, &mut found),
        },
    };
    Diagnostics::check(found)?;
    Ok(assessment)
}

fn unique(visible: &CaseList, hidden: &CaseList, found: &mut Vec<Diagnostic>) {
    let lists = [visible, hidden];
    let cases = || {
        lists.into_iter().flat_map(|list| {
            list.cases
                .iter()
                .map(move |listed| (list, &listed.declared))
        })
    };
    once_each(
        "case name",
        cases().map(|(list, case)| (list, &case.name)),
        found,
    );
    once_each(
        "title",
        cases().map(|(list, case)| (list, &case.title)),
        found,
    );
    let groups = lists
        .into_iter()
        .flat_map(|list| list.groups.iter().map(move |group| (list, &group.name)));
    once_each("group name", groups, found);
}

fn once_each<'a, T: Ord + 'a>(
    what: &str,
    entries: impl Iterator<Item = (&'a CaseList, &'a Spanned<T>)>,
    found: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for (list, entry) in entries {
        if !seen.insert(entry.get_ref()) {
            found.push(list.at(entry.span(), format!("{what} already used")));
        }
    }
}

fn scored(list: CaseList, found: &mut Vec<Diagnostic>) -> Scored {
    groups_hold_cases(&list, found);
    Scored {
        cases: list
            .cases
            .into_iter()
            .map(|listed| ScoredCase {
                score: listed.score(),
                case: listed.into_case(),
            })
            .collect(),
        groups: list
            .groups
            .into_iter()
            .map(|group| Group {
                name: group.name.into_inner(),
                weight: group.weight,
            })
            .collect(),
    }
}

fn groups_hold_cases(list: &CaseList, found: &mut Vec<Diagnostic>) {
    let declared: BTreeSet<&Id> = list
        .groups
        .iter()
        .map(|group| group.name.get_ref())
        .collect();
    let mut used = BTreeSet::new();
    for listed in &list.cases {
        let Some(group) = &listed.declared.group else {
            continue;
        };
        if let Some(weight) = &listed.declared.weight {
            found.push(list.at(
                weight.span(),
                "a case of a group has no weight: its group's counts",
            ));
        }
        if declared.contains(group.get_ref()) {
            used.insert(group.get_ref());
        } else {
            found.push(list.at(group.span(), "no `[[group]]` of this file has this name"));
        }
    }
    for group in &list.groups {
        if !used.contains(group.name.get_ref()) {
            found.push(list.at(group.name.span(), "this group holds no case"));
        }
    }
}

impl Listed {
    fn score(&self) -> Score {
        match (&self.declared.weight, &self.declared.group) {
            (_, Some(group)) => Score::Group(group.get_ref().clone()),
            (Some(weight), None) => Score::Weight(*weight.get_ref()),
            (None, None) => Score::Weight(NonZeroU32::MIN),
        }
    }

    fn into_case(self) -> Case {
        Case {
            name: self.declared.name.into_inner(),
            title: self.declared.title.into_inner(),
            input: self.input,
            expected: self.expected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::temp_dir;
    use VisibleCases::{Examples, Graded};
    use std::{fs, path::PathBuf};

    type Files<'a> = &'a [(&'a str, &'a str)];

    const SIMPLEST: &str = "[[case]]\nname = \"simplest\"\ntitle = \"Simplest\"\n";
    const VALIDATOR: &str =
        "[[case]]\nname = \"validator\"\ntitle = \"Validator\"\nvalidates = \"simplest\"\n";
    const VISIBLE: Files = &[
        ("visible/cases.toml", SIMPLEST),
        ("visible/simplest.in", "1 2\n"),
        ("visible/simplest.out", "3\n"),
    ];
    const HIDDEN: Files = &[
        ("hidden/cases.toml", VALIDATOR),
        ("hidden/validator.in", "5 6\n"),
        ("hidden/validator.out", "11\n"),
    ];

    fn exercise(name: &str, parts: &[Files]) -> PathBuf {
        let exercise = temp_dir(&format!("assessment-{name}"));
        for (file, contents) in parts.concat() {
            let path = exercise.join("assessment").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        exercise
    }

    fn case(name: &str, title: &str, input: &str, expected: &str) -> Case {
        Case {
            name: name.parse().unwrap(),
            title: Title::try_from(title.to_owned()).unwrap(),
            input: input.into(),
            expected: expected.into(),
        }
    }

    fn weighted(case: Case, weight: u32) -> ScoredCase {
        let weight = NonZeroU32::new(weight).unwrap();
        ScoredCase {
            case,
            score: Score::Weight(weight),
        }
    }

    #[track_caller]
    fn refusals(exercise: &Path, mode: VisibleCases) -> Vec<(String, Option<usize>, String)> {
        let assessment = exercise.join("assessment");
        let mut found: Vec<_> = read_assessment(exercise, mode)
            .unwrap_err()
            .as_slice()
            .iter()
            .map(|found| {
                let file = found.file.strip_prefix(&assessment).unwrap();
                let line = found.at.map(|at| at.line.get());
                (file.display().to_string(), line, found.message.clone())
            })
            .collect();
        found.sort();
        found
    }

    #[track_caller]
    fn assert_refused(
        exercise: &Path,
        mode: VisibleCases,
        expected: &[(&str, Option<usize>, &str)],
    ) {
        let found = refusals(exercise, mode);
        let places: Vec<_> = found
            .iter()
            .map(|(file, line, _)| (file.as_str(), *line))
            .collect();
        let wanted: Vec<_> = expected
            .iter()
            .map(|(file, line, _)| (*file, *line))
            .collect();
        assert_eq!(places, wanted, "{found:#?}");
        for ((_, _, message), (_, _, part)) in found.iter().zip(expected) {
            assert!(message.contains(part), "{message:?} lacks {part:?}");
        }
    }

    #[test]
    fn examples_keep_list_order() {
        let visible =
            "[[case]]\nname = \"b\"\ntitle = \"B\"\n[[case]]\nname = \"a\"\ntitle = \"A\"\n";
        let hidden = "[[case]]\nname = \"b-check\"\ntitle = \"B check\"\nvalidates = \"b\"\n\
                      [[case]]\nname = \"a-check\"\ntitle = \"A check\"\nvalidates = \"a\"\n\
                      [[case]]\nname = \"big\"\ntitle = \"Big\"\nweight = 3\n";
        let exercise = exercise(
            "examples",
            &[&[
                ("visible/cases.toml", visible),
                ("visible/b.in", "2"),
                ("visible/b.out", "4"),
                ("visible/a.in", "1"),
                ("visible/a.out", "2"),
                ("hidden/cases.toml", hidden),
                ("hidden/b-check.in", "20"),
                ("hidden/b-check.out", "40"),
                ("hidden/a-check.in", "10"),
                ("hidden/a-check.out", "20"),
                ("hidden/big.in", "99"),
                ("hidden/big.out", "198"),
            ]],
        );
        assert_eq!(
            read_assessment(&exercise, Examples).unwrap(),
            Assessment::Examples {
                examples: vec![case("b", "B", "2", "4"), case("a", "A", "1", "2")],
                hidden: Scored {
                    cases: vec![
                        weighted(case("b-check", "B check", "20", "40"), 1),
                        weighted(case("a-check", "A check", "10", "20"), 1),
                        weighted(case("big", "Big", "99", "198"), 3),
                    ],
                    groups: Vec::new(),
                },
            }
        );
    }

    #[test]
    fn graded_reads_weights_and_groups() {
        let visible = "[[case]]\nname = \"simplest\"\ntitle = \"Simplest\"\nweight = 2\n";
        let hidden = "[[group]]\nname = \"scale\"\nweight = 4\n[[group]]\nname = \"pair\"\n\
                      [[case]]\nname = \"large\"\ntitle = \"Large\"\ngroup = \"scale\"\n\
                      [[case]]\nname = \"edge\"\ntitle = \"Edge\"\n\
                      [[case]]\nname = \"huge\"\ntitle = \"Huge\"\ngroup = \"scale\"\n\
                      [[case]]\nname = \"twin\"\ntitle = \"Twin\"\ngroup = \"pair\"\n";
        let exercise = exercise(
            "graded",
            &[&[
                ("visible/cases.toml", visible),
                ("visible/simplest.in", "x"),
                ("visible/simplest.out", "y"),
                ("hidden/cases.toml", hidden),
                ("hidden/large.in", "x"),
                ("hidden/large.out", "y"),
                ("hidden/edge.in", "x"),
                ("hidden/edge.out", "y"),
                ("hidden/huge.in", "x"),
                ("hidden/huge.out", "y"),
                ("hidden/twin.in", "x"),
                ("hidden/twin.out", "y"),
            ]],
        );
        let grouped = |name: &str, title: &str, group: &str| ScoredCase {
            case: case(name, title, "x", "y"),
            score: Score::Group(group.parse().unwrap()),
        };
        let group = |name: &str, weight| Group {
            name: name.parse().unwrap(),
            weight: NonZeroU32::new(weight).unwrap(),
        };
        assert_eq!(
            read_assessment(&exercise, Graded).unwrap(),
            Assessment::Graded {
                visible: Scored {
                    cases: vec![weighted(case("simplest", "Simplest", "x", "y"), 2)],
                    groups: Vec::new(),
                },
                hidden: Scored {
                    cases: vec![
                        grouped("large", "Large", "scale"),
                        weighted(case("edge", "Edge", "x", "y"), 1),
                        grouped("huge", "Huge", "scale"),
                        grouped("twin", "Twin", "pair"),
                    ],
                    groups: vec![group("scale", 4), group("pair", 1)],
                },
            }
        );
    }

    #[test]
    fn hidden_only_examples_accepted() {
        let hidden = "[[case]]\nname = \"only\"\ntitle = \"Only\"\n";
        let exercise = exercise(
            "hidden-only",
            &[&[
                ("hidden/cases.toml", hidden),
                ("hidden/only.in", "1"),
                ("hidden/only.out", "1"),
            ]],
        );
        assert_eq!(
            read_assessment(&exercise, Examples).unwrap(),
            Assessment::Examples {
                examples: Vec::new(),
                hidden: Scored {
                    cases: vec![weighted(case("only", "Only", "1", "1"), 1)],
                    groups: Vec::new(),
                },
            }
        );
    }

    #[test]
    fn exercise_without_case_refused() {
        assert_refused(&exercise("none", &[]), Examples, &[("", None, "no case")]);
    }

    #[test]
    fn missing_data_refused_at_name() {
        let exercise = exercise(
            "missing-out",
            &[&[
                ("visible/cases.toml", SIMPLEST),
                ("visible/simplest.in", "1 2\n"),
            ]],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(2), "simplest.out")],
        );
    }

    #[test]
    fn undeclared_file_refused() {
        let exercise = exercise("undeclared", &[VISIBLE, &[("visible/extra.in", "")]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/extra.in", None, "not declared")],
        );
    }

    #[test]
    fn translation_not_yet_supported() {
        let exercise = exercise("translation", &[VISIBLE, &[("visible/cases.en.toml", "")]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.en.toml", None, "not yet supported")],
        );
    }

    #[test]
    fn empty_list_refused() {
        let exercise = exercise("empty-list", &[&[("visible/cases.toml", "")]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", None, "no case")],
        );
    }

    #[test]
    fn missing_list_refused() {
        let exercise = exercise("missing-list", &[&VISIBLE[1..]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", None, "No such file")],
        );
    }

    #[test]
    fn visibility_must_be_a_directory() {
        let exercise = exercise("not-a-dir", &[&[("visible", "")]]);
        assert_refused(&exercise, Graded, &[("visible", None, "directory")]);
    }

    #[test]
    fn non_utf8_list_refused() {
        let exercise = exercise("non-utf8", &[VISIBLE]);
        fs::write(exercise.join("assessment/visible/cases.toml"), [0xff]).unwrap();
        assert_refused(&exercise, Graded, &[("visible/cases.toml", None, "UTF-8")]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_data_refused() {
        let exercise = exercise("symlink", &[VISIBLE]);
        let input = exercise.join("assessment/visible/simplest.in");
        fs::remove_file(&input).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", &input).unwrap();
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(2), "not a regular file")],
        );
    }

    #[test]
    fn reserved_case_field_refused() {
        let list = format!("{SIMPLEST}generate = {{ by = \"big\" }}\n");
        let exercise = exercise("reserved", &[VISIBLE, &[("visible/cases.toml", &list)]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(4), "not yet supported")],
        );
    }

    #[test]
    fn unknown_case_field_refused() {
        let list = format!("{SIMPLEST}input = \"1 2\"\n");
        let exercise = exercise("unknown", &[VISIBLE, &[("visible/cases.toml", &list)]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(4), "unknown field `input`")],
        );
    }

    #[test]
    fn blank_case_title_refused() {
        let list = "[[case]]\nname = \"simplest\"\ntitle = \" \"\n";
        let exercise = exercise("blank-title", &[VISIBLE, &[("visible/cases.toml", list)]]);
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(3), "one line")],
        );
    }

    #[test]
    fn file_errors_reported_together() {
        let exercise = exercise(
            "together",
            &[
                &[
                    ("visible/cases.toml", SIMPLEST),
                    ("visible/simplest.in", "1 2\n"),
                ],
                HIDDEN,
                &[("hidden/stray.out", "")],
            ],
        );
        assert_refused(
            &exercise,
            Examples,
            &[
                ("hidden/stray.out", None, "not declared"),
                ("visible/cases.toml", Some(2), "simplest.out"),
            ],
        );
    }

    #[test]
    fn duplicate_name_refused() {
        let hidden = SIMPLEST.replace("Simplest", "Again");
        let exercise = exercise(
            "same-name",
            &[
                VISIBLE,
                &[
                    ("hidden/cases.toml", &hidden),
                    ("hidden/simplest.in", "1"),
                    ("hidden/simplest.out", "1"),
                ],
            ],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("hidden/cases.toml", Some(2), "case name already used")],
        );
    }

    #[test]
    fn duplicate_title_refused() {
        let hidden = VALIDATOR
            .replace("\"Validator\"", "\"Simplest\"")
            .replace("validates = \"simplest\"\n", "");
        let exercise = exercise(
            "same-title",
            &[VISIBLE, HIDDEN, &[("hidden/cases.toml", &hidden)]],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("hidden/cases.toml", Some(3), "title already used")],
        );
    }

    #[test]
    fn duplicate_group_refused() {
        let visible = format!("[[group]]\nname = \"g\"\n{SIMPLEST}group = \"g\"\n");
        let hidden = "[[group]]\nname = \"g\"\n[[case]]\nname = \"validator\"\ntitle = \"Validator\"\ngroup = \"g\"\n";
        let exercise = exercise(
            "same-group",
            &[
                VISIBLE,
                HIDDEN,
                &[
                    ("visible/cases.toml", &visible),
                    ("hidden/cases.toml", hidden),
                ],
            ],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("hidden/cases.toml", Some(2), "group name already used")],
        );
    }

    #[test]
    fn grouped_weight_refused() {
        let visible = format!("[[group]]\nname = \"g\"\n{SIMPLEST}group = \"g\"\nweight = 2\n");
        let exercise = exercise(
            "grouped-weight",
            &[VISIBLE, &[("visible/cases.toml", &visible)]],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(7), "no weight")],
        );
    }

    #[test]
    fn undeclared_group_refused() {
        let visible = format!("{SIMPLEST}group = \"nope\"\n");
        let exercise = exercise(
            "undeclared-group",
            &[VISIBLE, &[("visible/cases.toml", &visible)]],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(4), "no `[[group]]`")],
        );
    }

    #[test]
    fn empty_group_refused() {
        let visible = format!("[[group]]\nname = \"g\"\n{SIMPLEST}");
        let exercise = exercise(
            "empty-group",
            &[VISIBLE, &[("visible/cases.toml", &visible)]],
        );
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(2), "holds no case")],
        );
    }
}
