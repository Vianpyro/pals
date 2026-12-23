//! The programs that write the inputs of an exercise's generated cases (ADR-0048)

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use content::{
    Visibility,
    assessment::{Case, Source},
};
use contracts::{Files, Id};

use crate::{
    Failure,
    failure::all,
    program::{optional_directories, program},
};

const GENERATORS: &str = "generators";

pub(crate) type Generators = BTreeMap<Id, Generator>;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Generator {
    pub(crate) pack: Id,
    pub(crate) files: Files,
}

pub(crate) fn generators(exercise: &Path) -> Result<Generators, Failure> {
    let dirs = optional_directories(&exercise.join(GENERATORS))?;
    let read = all(dirs
        .into_iter()
        .map(|(name, dir)| Ok((name, generator(&dir)?))))?;
    Ok(read.into_iter().collect())
}

// Two packs would be two programs for one input, with nothing to say which one writes it
fn generator(dir: &Path) -> Result<Generator, Failure> {
    let packs = optional_directories(dir)?;
    let Ok([(pack, dir)]) = <[_; 1]>::try_from(packs) else {
        return Err(Failure::invalid(dir, "expected one pack directory"));
    };
    let files = program(&dir)?;
    Ok(Generator { pack, files })
}

pub(crate) fn all_used(
    exercise: &Path,
    generators: &Generators,
    cases: &[(Visibility, Case)],
) -> Result<(), Failure> {
    let used: BTreeSet<&Id> = cases
        .iter()
        .filter_map(|(_, case)| match &case.data {
            Source::Generated(recipe) => Some(&recipe.by),
            Source::Written(_) => None,
        })
        .collect();
    let unused = generators.keys().filter(|name| !used.contains(name));
    all(unused.map(|name| {
        let dir = exercise.join(GENERATORS).join(name.as_str());
        Err::<(), _>(Failure::invalid(&dir, "no case uses this generator"))
    }))
    .map(drop)
}

#[cfg(test)]
mod tests {
    use std::{fmt::Debug, fs, path::PathBuf};

    use super::*;
    use crate::{
        fixtures::{assert_invalid, temp_dir},
        read_exercise,
    };

    const PYTHON: (&str, &str) = ("generators/big/python/main.py", "print(1)\n");

    fn exercise_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let exercise = temp_dir(name);
        for (file, text) in files {
            let path = exercise.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        exercise
    }

    #[track_caller]
    fn assert_refused<T: Debug>(
        exercise: &Path,
        result: Result<T, Failure>,
        file: &str,
        why: &str,
    ) {
        let found = assert_invalid(result);
        let [found] = found.as_slice() else {
            panic!("expected one diagnostic, got {found}");
        };
        assert_eq!(found.file, exercise.join(file));
        assert_eq!(found.message, why);
    }

    #[test]
    fn generators_read_with_pack() {
        let exercise = exercise_with(
            "generators-read",
            &[PYTHON, ("generators/tree/c/main.c", "int main(void) {}\n")],
        );
        let found = generators(&exercise).unwrap();
        let listed: Vec<_> = found
            .iter()
            .map(|(name, generator)| (name.as_str(), generator.pack.as_str()))
            .collect();
        assert_eq!(listed, [("big", "python"), ("tree", "c")]);
        let big = &found[&"big".parse().unwrap()];
        assert_eq!(big.files.iter().next().unwrap().source, "print(1)\n");
    }

    #[test]
    fn generators_are_optional() {
        let exercise = exercise_with("generators-none", &[]);
        assert!(generators(&exercise).unwrap().is_empty());
    }

    #[test]
    fn unreadable_generators_are_io() {
        let exercise = exercise_with("generators-io", &[("file", "")]).join("file");
        assert!(matches!(generators(&exercise), Err(Failure::Io(_))));
    }

    #[test]
    fn generator_has_one_pack() {
        let files = &[PYTHON, ("generators/big/c/main.c", "int main(void) {}\n")];
        let exercise = exercise_with("generators-two", files);
        let found = generators(&exercise);
        assert_refused(
            &exercise,
            found,
            "generators/big",
            "expected one pack directory",
        );

        let exercise = exercise_with("generators-no-pack", &[]);
        fs::create_dir_all(exercise.join("generators/big")).unwrap();
        let found = generators(&exercise);
        assert_refused(
            &exercise,
            found,
            "generators/big",
            "expected one pack directory",
        );
    }

    #[test]
    fn blank_generator_refused() {
        let files = &[("generators/big/python/main.py", "")];
        let exercise = exercise_with("generators-blank", files);
        let found = generators(&exercise);
        assert_refused(&exercise, found, "generators/big/python", "holds no code");
    }

    #[test]
    fn unused_generator_refused() {
        let exercise = exercise_with(
            "generators-unused",
            &[
                ("exercise.toml", "title = \"Sum\"\n[code]\n"),
                ("statement.md", ""),
                ("solution/python/main.py", "print(3)\n"),
                ("assessment/c/hidden/test_sum.c", "void test_sum(void) {}\n"),
                ("solution/c/sum.c", "int sum;\n"),
                PYTHON,
            ],
        );
        let found = read_exercise(&exercise);
        let why = "no case uses this generator";
        assert_refused(&exercise, found, "generators/big", why);
    }
}
