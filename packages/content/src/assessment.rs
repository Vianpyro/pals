//! The cases of a code exercise, as its `assessment/` declares them (ADR-0033, ADR-0048)

mod generated;
mod list;
mod recipe;

use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU32,
    path::Path,
};

use contracts::Id;
use toml::Spanned;

use crate::{
    Visibility, VisibleCases,
    diagnostics::{Diagnostic, Diagnostics},
    title::Title,
};
pub use generated::Generated;
use list::{CaseList, Listed, misplaced};
pub use recipe::{Args, Recipe};

// The judge keeps at least this much output, so any expected output can match
pub const MAX_CASE_FILE: u64 = 16 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Assessment<E = Vec<u8>> {
    /// Visible cases weigh nothing; a hidden case validates each one
    Examples {
        examples: Vec<Case<Source<E>>>,
        hidden: Scored<E>,
        validators: BTreeMap<Id, Id>,
    },
    Graded {
        visible: Scored<E>,
        hidden: Scored<E>,
    },
}

/// `D` is what the case knows of its data: their `Source` as authored, or the `Data` a run needs
#[derive(Debug, PartialEq, Eq)]
pub struct Case<D = Source> {
    pub name: Id,
    pub title: Option<Title>,
    pub data: D,
}

/// `E` is the expected output: `Vec<u8>`, or `Option<Vec<u8>>` while `judge prove --fix` may write it
#[derive(Debug, PartialEq, Eq)]
pub enum Source<E = Vec<u8>> {
    Written(Data<E>),
    Generated(Recipe),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Data<E = Vec<u8>> {
    pub input: Vec<u8>,
    pub expected: E,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Scored<E = Vec<u8>> {
    pub cases: Vec<ScoredCase<E>>,
    pub groups: Vec<Group>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ScoredCase<E = Vec<u8>> {
    pub case: Case<Source<E>>,
    pub score: Score,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Score {
    Weight(NonZeroU32),
    /// All or nothing, so only the group's weight counts
    Group(Id),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub name: Id,
    pub weight: NonZeroU32,
}

impl<E> Assessment<E> {
    pub fn into_cases(self) -> Vec<(Visibility, Case<Source<E>>)> {
        let (visible, hidden) = match self {
            Self::Examples {
                examples, hidden, ..
            } => (examples, hidden),
            Self::Graded { visible, hidden } => (visible.into_cases(), hidden),
        };
        let visible = visible.into_iter().map(|case| (Visibility::Visible, case));
        let hidden = hidden
            .into_cases()
            .into_iter()
            .map(|case| (Visibility::Hidden, case));
        visible.chain(hidden).collect()
    }

    /// The example each validator validates, none when the visible cases are graded
    pub fn validators(&self) -> BTreeMap<Id, Id> {
        match self {
            Self::Examples { validators, .. } => validators.clone(),
            Self::Graded { .. } => BTreeMap::new(),
        }
    }
}

impl<E> Scored<E> {
    fn into_cases(self) -> Vec<Case<Source<E>>> {
        self.cases.into_iter().map(|scored| scored.case).collect()
    }
}

impl Case {
    /// The case with its data, which `generated` finds by its name when they are not written
    pub fn resolve<F>(
        self,
        generated: impl FnOnce(&Id) -> Result<Data, F>,
    ) -> Result<Case<Data>, F> {
        let data = match self.data {
            Source::Written(data) => data,
            Source::Generated(_) => generated(&self.name)?,
        };
        Ok(Case {
            name: self.name,
            title: self.title,
            data,
        })
    }
}

impl<E> Source<E> {
    /// Known before any generator runs, so two recipes that write the same bytes are not caught
    fn same_input(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Written(one), Self::Written(other)) => one.input == other.input,
            (Self::Generated(one), Self::Generated(other)) => one == other,
            _ => false,
        }
    }
}

pub fn read_assessment(exercise: &Path, mode: VisibleCases) -> Result<Assessment, Diagnostics> {
    let dir = exercise.join("assessment");
    let mut found = Vec::new();
    let (visible, hidden) = lists(&dir, &mut found);
    let (visible, hidden) = (visible.written(&mut found), hidden.written(&mut found));
    Diagnostics::check(found)?;
    assess(exercise, visible, hidden, mode)
}

/// Every check of `read_assessment` but the expected outputs, which `judge prove --fix` writes
pub fn read_to_fix(
    exercise: &Path,
    mode: VisibleCases,
) -> Result<Assessment<Option<Vec<u8>>>, Diagnostics> {
    let dir = exercise.join("assessment");
    let mut found = Vec::new();
    let (visible, hidden) = lists(&dir, &mut found);
    Diagnostics::check(found)?;
    assess(exercise, visible, hidden, mode)
}

type Lists = (CaseList<Option<Vec<u8>>>, CaseList<Option<Vec<u8>>>);

fn lists(dir: &Path, found: &mut Vec<Diagnostic>) -> Lists {
    misplaced(dir, found);
    let visible = CaseList::read(&dir.join(Visibility::Visible.dir()), found);
    let hidden = CaseList::read(&dir.join(Visibility::Hidden.dir()), found);
    (visible, hidden)
}

fn assess<E>(
    exercise: &Path,
    visible: CaseList<E>,
    hidden: CaseList<E>,
    mode: VisibleCases,
) -> Result<Assessment<E>, Diagnostics> {
    let mut found = Vec::new();
    if visible.cases.is_empty() && hidden.cases.is_empty() {
        found.push(Diagnostic::file(
            &exercise.join("assessment"),
            "no case: expected `visible/` or `hidden/`",
        ));
    }
    unique(&visible, &hidden, &mut found);
    generators_exist(exercise, [&visible, &hidden], &mut found);
    only_hidden_validates(&visible, &mut found);
    let assessment = match mode {
        VisibleCases::Examples => examples(visible, hidden, &mut found),
        VisibleCases::Graded => graded(visible, hidden, &mut found),
    };
    Diagnostics::check(found)?;
    Ok(assessment)
}

fn unique<E>(visible: &CaseList<E>, hidden: &CaseList<E>, found: &mut Vec<Diagnostic>) {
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
        cases().filter_map(|(list, case)| Some((list, case.title.as_ref()?))),
        found,
    );
    let groups = lists
        .into_iter()
        .flat_map(|list| list.groups.iter().map(move |group| (list, &group.name)));
    once_each("group name", groups, found);
}

fn once_each<'a, T: Ord + 'a, E: 'a>(
    what: &str,
    entries: impl Iterator<Item = (&'a CaseList<E>, &'a Spanned<T>)>,
    found: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for (list, entry) in entries {
        if !seen.insert(entry.get_ref()) {
            found.push(list.at(entry.span(), format!("{what} already used")));
        }
    }
}

fn only_hidden_validates<E>(visible: &CaseList<E>, found: &mut Vec<Diagnostic>) {
    for listed in &visible.cases {
        if let Some(target) = &listed.declared.validates {
            found.push(visible.at(target.span(), "only a hidden case validates"));
        }
    }
}

fn examples<E>(
    visible: CaseList<E>,
    hidden: CaseList<E>,
    found: &mut Vec<Diagnostic>,
) -> Assessment<E> {
    const WEIGHTLESS: &str = "a visible case weighs nothing when `visible_cases = \"examples\"`";
    for listed in &visible.cases {
        let declared = &listed.declared;
        let weight = declared.weight.as_ref().map(Spanned::span);
        let group = declared.group.as_ref().map(Spanned::span);
        for span in weight.into_iter().chain(group) {
            found.push(visible.at(span, WEIGHTLESS));
        }
    }
    for group in &visible.groups {
        found.push(visible.at(group.name.span(), WEIGHTLESS));
    }
    Assessment::Examples {
        validators: validators(&visible, &hidden, found),
        examples: visible.cases.into_iter().map(Listed::into_case).collect(),
        hidden: scored(hidden, found),
    }
}

fn validators<E>(
    visible: &CaseList<E>,
    hidden: &CaseList<E>,
    found: &mut Vec<Diagnostic>,
) -> BTreeMap<Id, Id> {
    let examples: BTreeMap<&Id, &Listed<E>> = visible
        .cases
        .iter()
        .map(|listed| (listed.declared.name.get_ref(), listed))
        .collect();
    let mut validators = BTreeMap::new();
    for listed in &hidden.cases {
        let Some(target) = &listed.declared.validates else {
            continue;
        };
        match examples.get(target.get_ref()) {
            None => found.push(hidden.at(target.span(), "no visible case has this name")),
            Some(example) => {
                let validator = listed.declared.name.get_ref().clone();
                validators.insert(validator, target.get_ref().clone());
                if example.source.same_input(&listed.source) {
                    found.push(hidden.at(
                        target.span(),
                        "same input as its example: validates nothing",
                    ))
                }
            }
        }
    }
    for listed in &visible.cases {
        let name = &listed.declared.name;
        if !validators.values().any(|example| example == name.get_ref()) {
            found.push(visible.at(name.span(), "no hidden case validates this example"));
        }
    }
    validators
}

fn generators_exist<E>(exercise: &Path, lists: [&CaseList<E>; 2], found: &mut Vec<Diagnostic>) {
    for list in lists {
        for recipe in list
            .cases
            .iter()
            .filter_map(|c| c.declared.generate.as_ref())
        {
            let generator = Path::new("generators").join(recipe.by.get_ref().as_str());
            if !exercise.join(&generator).is_dir() {
                let message = format!("no {}/", generator.display());
                found.push(list.at(recipe.by.span(), message));
            }
        }
    }
}

fn graded<E>(
    visible: CaseList<E>,
    hidden: CaseList<E>,
    found: &mut Vec<Diagnostic>,
) -> Assessment<E> {
    for listed in &hidden.cases {
        if let Some(target) = &listed.declared.validates {
            found.push(hidden.at(
                target.span(),
                "`validates` needs `visible_cases = \"examples\"`",
            ));
        }
    }
    Assessment::Graded {
        visible: scored(visible, found),
        hidden: scored(hidden, found),
    }
}

fn scored<E>(list: CaseList<E>, found: &mut Vec<Diagnostic>) -> Scored<E> {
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

fn groups_hold_cases<E>(list: &CaseList<E>, found: &mut Vec<Diagnostic>) {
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

impl<E> Listed<E> {
    fn score(&self) -> Score {
        match (&self.declared.weight, &self.declared.group) {
            (_, Some(group)) => Score::Group(group.get_ref().clone()),
            (Some(weight), None) => Score::Weight(*weight.get_ref()),
            (None, None) => Score::Weight(NonZeroU32::MIN),
        }
    }

    fn into_case(self) -> Case<Source<E>> {
        Case {
            name: self.declared.name.into_inner(),
            title: self.declared.title.map(Spanned::into_inner),
            data: self.source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Family, fixtures::temp_dir, read_manifest};
    use Visibility::{Hidden, Visible};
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
            title: Some(Title::try_from(title.to_owned()).unwrap()),
            data: Source::Written(Data {
                input: input.into(),
                expected: expected.into(),
            }),
        }
    }

    fn weighted(case: Case, weight: u32) -> ScoredCase {
        let weight = NonZeroU32::new(weight).unwrap();
        ScoredCase {
            case,
            score: Score::Weight(weight),
        }
    }

    fn pairs(names: &[(&str, &str)]) -> BTreeMap<Id, Id> {
        let id = |name: &str| name.parse().unwrap();
        names
            .iter()
            .map(|(one, other)| (id(one), id(other)))
            .collect()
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
                validators: pairs(&[("b-check", "b"), ("a-check", "a")]),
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
                validators: BTreeMap::new(),
            }
        );
    }

    #[test]
    fn titles_are_optional() {
        let visible = "[[case]]\nname = \"a\"\n[[case]]\nname = \"b\"\n";
        let exercise = exercise(
            "untitled",
            &[&[
                ("visible/cases.toml", visible),
                ("visible/a.in", "1"),
                ("visible/a.out", "1"),
                ("visible/b.in", "2"),
                ("visible/b.out", "2"),
            ]],
        );
        let cases = read_assessment(&exercise, Graded).unwrap().into_cases();
        assert_eq!(cases.len(), 2);
        assert!(cases.iter().all(|(_, case)| case.title.is_none()));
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

    #[cfg(unix)]
    #[test]
    fn linked_directory_refused() {
        let exercise = exercise("linked-dir", &[VISIBLE]);
        let assessment = exercise.join("assessment");
        fs::rename(assessment.join("visible"), exercise.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink("../elsewhere", assessment.join("visible")).unwrap();
        assert_refused(&exercise, Graded, &[("visible", None, "directory")]);
    }

    #[test]
    fn oversized_data_refused() {
        let exercise = exercise("oversized", &[VISIBLE]);
        fs::File::create(exercise.join("assessment/visible/simplest.in"))
            .unwrap()
            .set_len(MAX_CASE_FILE + 1)
            .unwrap();
        assert_refused(
            &exercise,
            Graded,
            &[("visible/cases.toml", Some(2), "simplest.in: not a regular")],
        );
    }

    #[test]
    fn misplaced_data_refused() {
        let exercise = exercise("misplaced", &[VISIBLE, &[("1.in", ""), ("1.out", "")]]);
        assert_refused(
            &exercise,
            Graded,
            &[("1.in", None, "belongs in"), ("1.out", None, "belongs in")],
        );
    }

    #[test]
    fn path_is_said_once() {
        let exercise = exercise("said-once", &[&VISIBLE[1..]]);
        let diagnostics = read_assessment(&exercise, Graded).unwrap_err();
        assert_eq!(diagnostics.to_string().matches("cases.toml").count(), 1);
    }

    const LARGE: &str = "[[case]]\nname = \"large\"\n\
                         generate = { by = \"big\", args = [\"100000\", \"-x\"], seed = 7 }\n";
    const BIG: (&str, &str) = ("../generators/big/python/main.py", "print(1)\n");

    #[test]
    fn generated_case_keeps_recipe() {
        let exercise = exercise("generated", &[&[("hidden/cases.toml", LARGE), BIG]]);
        let mut cases = read_assessment(&exercise, Examples).unwrap().into_cases();
        let (visibility, case) = cases.remove(0);
        assert_eq!((visibility, case.name.as_str()), (Hidden, "large"));
        let Source::Generated(recipe) = &case.data else {
            panic!("expected a recipe, got {case:?}");
        };
        assert_eq!((recipe.by.as_str(), recipe.seed), ("big", 7));
        assert_eq!(recipe.args.as_slice(), ["100000", "-x"]);
    }

    #[test]
    fn generated_case_needs_seed() {
        let list = LARGE.replace(", seed = 7", "");
        let exercise = exercise("no-seed", &[&[("hidden/cases.toml", &list), BIG]]);
        assert_refused(
            &exercise,
            Examples,
            &[("hidden/cases.toml", Some(3), "missing field `seed`")],
        );
    }

    #[test]
    fn unknown_generator_refused() {
        let exercise = exercise("no-generator", &[&[("hidden/cases.toml", LARGE)]]);
        assert_refused(
            &exercise,
            Examples,
            &[("hidden/cases.toml", Some(3), "no generators/big/")],
        );
    }

    #[test]
    fn generated_data_file_refused() {
        let files = &[("hidden/cases.toml", LARGE), ("hidden/large.out", "1"), BIG];
        assert_refused(
            &exercise("generated-file", &[files]),
            Examples,
            &[("hidden/large.out", None, "its case is generated")],
        );
    }

    #[test]
    fn validator_same_recipe_refused() {
        let visible = LARGE.replace("large", "simplest");
        let hidden = format!("{LARGE}validates = \"simplest\"\n");
        let lists = |hidden: &str| {
            let files = &[
                ("visible/cases.toml", visible.as_str()),
                ("hidden/cases.toml", hidden),
                BIG,
            ];
            exercise("same-recipe", &[files])
        };
        assert_refused(
            &lists(&hidden),
            Examples,
            &[("hidden/cases.toml", Some(4), "same input")],
        );
        let reseeded = hidden.replace("seed = 7", "seed = 8");
        read_assessment(&lists(&reseeded), Examples).unwrap();
    }

    #[test]
    fn fix_keeps_generated_case() {
        let exercise = exercise("fix-generated", &[&[("hidden/cases.toml", LARGE), BIG]]);
        let cases = read_to_fix(&exercise, Examples).unwrap().into_cases();
        assert!(matches!(cases[0].1.data, Source::Generated(_)));
    }

    #[test]
    fn only_generated_data_is_sought() {
        let data = |input: &str| Data {
            input: input.into(),
            expected: b"3".to_vec(),
        };
        let written = case("written", "Written", "1 2", "3");
        let found = written.resolve(|_| Err("sought")).unwrap();
        assert_eq!(found.data, data("1 2"));

        let exercise = exercise("resolve", &[&[("hidden/cases.toml", LARGE), BIG]]);
        let mut cases = read_assessment(&exercise, Examples).unwrap().into_cases();
        let found = cases.remove(0).1.resolve(|name| {
            assert_eq!(name.as_str(), "large");
            Ok::<_, ()>(data("9"))
        });
        assert_eq!(found.unwrap().data, data("9"));
    }

    #[test]
    fn reserved_case_field_refused() {
        let list = format!("{SIMPLEST}interactor = \"peer\"\n");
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

    const UNWRITTEN: Files = &[
        ("visible/cases.toml", SIMPLEST),
        ("visible/simplest.in", "1 2\n"),
    ];

    #[test]
    fn unwritten_output_is_kept() {
        let exercise = exercise("unwritten", &[UNWRITTEN, HIDDEN]);
        let cases = read_to_fix(&exercise, Examples).unwrap().into_cases();
        let outputs: Vec<_> = cases
            .iter()
            .map(|(visibility, case)| {
                let Source::Written(data) = &case.data else {
                    panic!("expected written data, got {case:?}");
                };
                (*visibility, case.name.as_str(), data.expected.as_deref())
            })
            .collect();
        assert_eq!(
            outputs,
            [
                (Visible, "simplest", None),
                (Hidden, "validator", Some(&b"11\n"[..])),
            ]
        );
    }

    #[test]
    fn unwritten_keeps_other_refusals() {
        let exercise = exercise(
            "unwritten-stray",
            &[UNWRITTEN, HIDDEN, &[("hidden/stray.out", "")]],
        );
        let found = read_to_fix(&exercise, Examples).unwrap_err();
        let files: Vec<_> = found.as_slice().iter().map(|at| &at.file).collect();
        assert_eq!(files, [&exercise.join("assessment/hidden/stray.out")]);
    }

    #[test]
    fn unwritten_needs_input() {
        let exercise = exercise(
            "unwritten-input",
            &[
                &[
                    ("visible/cases.toml", SIMPLEST),
                    ("visible/simplest.out", "3\n"),
                ],
                HIDDEN,
            ],
        );
        let found = read_to_fix(&exercise, Examples).unwrap_err();
        assert!(
            found.as_slice()[0].message.contains("simplest.in"),
            "{found}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn unwritten_needs_regular_out() {
        let exercise = exercise(
            "unwritten-link",
            &[
                &[
                    ("visible/cases.toml", SIMPLEST),
                    ("visible/simplest.in", "1 2\n"),
                ],
                HIDDEN,
            ],
        );
        let output = exercise.join("assessment/visible/simplest.out");
        std::os::unix::fs::symlink("/etc/hostname", output).unwrap();
        let found = read_to_fix(&exercise, Examples).unwrap_err();
        let message = &found.as_slice()[0].message;
        assert!(message.contains("simplest.out: not a regular"), "{found}");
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
    fn validators_name_examples() {
        let exercise = exercise("validators", &[VISIBLE, HIDDEN]);
        let assessment = read_assessment(&exercise, Examples).unwrap();
        assert_eq!(assessment.validators(), pairs(&[("validator", "simplest")]));
    }

    #[test]
    fn example_needs_a_validator() {
        let exercise = exercise("unvalidated", &[VISIBLE]);
        assert_refused(
            &exercise,
            Examples,
            &[("visible/cases.toml", Some(2), "no hidden case validates")],
        );
    }

    #[test]
    fn validator_of_unknown_example() {
        let hidden = VALIDATOR.replace("validates = \"simplest\"", "validates = \"other\"");
        let exercise = exercise(
            "unknown-example",
            &[VISIBLE, HIDDEN, &[("hidden/cases.toml", &hidden)]],
        );
        assert_refused(
            &exercise,
            Examples,
            &[
                (
                    "hidden/cases.toml",
                    Some(4),
                    "no visible case has this name",
                ),
                ("visible/cases.toml", Some(2), "no hidden case validates"),
            ],
        );
    }

    #[test]
    fn validator_same_input_refused() {
        let exercise = exercise(
            "same-input",
            &[VISIBLE, HIDDEN, &[("hidden/validator.in", "1 2\n")]],
        );
        assert_refused(
            &exercise,
            Examples,
            &[("hidden/cases.toml", Some(4), "same input")],
        );
    }

    #[test]
    fn example_weight_refused() {
        let visible = format!("{SIMPLEST}weight = 2\n");
        let exercise = exercise(
            "example-weight",
            &[VISIBLE, HIDDEN, &[("visible/cases.toml", &visible)]],
        );
        assert_refused(
            &exercise,
            Examples,
            &[("visible/cases.toml", Some(4), "weighs nothing")],
        );
    }

    #[test]
    fn example_group_refused() {
        let visible = format!("[[group]]\nname = \"g\"\n{SIMPLEST}group = \"g\"\n");
        let exercise = exercise(
            "example-group",
            &[VISIBLE, HIDDEN, &[("visible/cases.toml", &visible)]],
        );
        assert_refused(
            &exercise,
            Examples,
            &[
                ("visible/cases.toml", Some(2), "weighs nothing"),
                ("visible/cases.toml", Some(6), "weighs nothing"),
            ],
        );
    }

    #[test]
    fn graded_refuses_validates() {
        let exercise = exercise("graded-validates", &[VISIBLE, HIDDEN]);
        assert_refused(
            &exercise,
            Graded,
            &[("hidden/cases.toml", Some(4), "needs `visible_cases")],
        );
    }

    #[test]
    fn visible_case_cannot_validate() {
        let visible = format!("{SIMPLEST}validates = \"simplest\"\n");
        let exercise = exercise(
            "visible-validates",
            &[VISIBLE, HIDDEN, &[("visible/cases.toml", &visible)]],
        );
        assert_refused(
            &exercise,
            Examples,
            &[("visible/cases.toml", Some(4), "only a hidden case")],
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

    fn run_order(assessment: Assessment) -> Vec<(Visibility, String)> {
        assessment
            .into_cases()
            .into_iter()
            .map(|(visibility, case)| (visibility, case.name.as_str().to_owned()))
            .collect()
    }

    #[test]
    fn example_runs_visible_first() {
        let sum =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/content/exercises/sum");
        let Family::Code(code) = read_manifest(&sum).unwrap().family;
        let assessment = read_assessment(&sum, code.visible_cases).unwrap();
        assert_eq!(
            run_order(assessment),
            [
                (Visible, "basic".to_owned()),
                (Visible, "negative".to_owned()),
                (Hidden, "beyond-int32".to_owned()),
                (Hidden, "largest".to_owned()),
                (Hidden, "smallest".to_owned()),
            ]
        );
    }

    #[test]
    fn graded_runs_visible_first() {
        let hidden = VALIDATOR.replace("validates = \"simplest\"\n", "");
        let exercise = exercise(
            "graded-order",
            &[VISIBLE, HIDDEN, &[("hidden/cases.toml", &hidden)]],
        );
        assert_eq!(
            run_order(read_assessment(&exercise, Graded).unwrap()),
            [
                (Visible, "simplest".to_owned()),
                (Hidden, "validator".to_owned())
            ]
        );
    }

    #[test]
    fn half_translated_name_is_undeclared() {
        let exercise = exercise(
            "half-translated",
            &[
                VISIBLE,
                &[("visible/cases.txt", ""), ("visible/notes.toml", "")],
            ],
        );
        assert_refused(
            &exercise,
            Graded,
            &[
                ("visible/cases.txt", None, "not declared"),
                ("visible/notes.toml", None, "not declared"),
            ],
        );
    }

    #[test]
    fn unreadable_assessment_is_refused() {
        let exercise = temp_dir("assessment-unreadable");
        fs::write(exercise.join("assessment"), "").unwrap();
        assert_refused(
            &exercise,
            Graded,
            &[
                ("", None, "Not a directory"),
                ("hidden", None, "Not a directory"),
                ("visible", None, "Not a directory"),
            ],
        );
    }
}
