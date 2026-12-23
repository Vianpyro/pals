//! The reference solutions of an exercise, read as a student's submission is (ADR-0048)

use std::{collections::BTreeMap, path::Path};

use content::Suites;
use contracts::{Files, Id};

use crate::{
    Failure,
    failure::all,
    program::{optional_directories, program},
};

const SOLUTION: &str = "solution";

pub type References = BTreeMap<Id, Files>;

pub fn references(exercise: &Path) -> Result<References, Failure> {
    let dir = exercise.join(SOLUTION);
    let packs = optional_directories(&dir)?;
    if packs.is_empty() {
        return Err(Failure::invalid(
            &dir,
            "a code exercise needs a reference solution in solution/<pack>/",
        ));
    }
    let read = all(packs
        .into_iter()
        .map(|(pack, dir)| Ok((pack, program(&dir)?))))?;
    Ok(read.into_iter().collect())
}

/// Unit tests are written in one language, so only a reference in that pack can pass them
pub(crate) fn unit_references(
    exercise: &Path,
    suites: &BTreeMap<Id, Suites>,
    references: &References,
) -> Result<(), Failure> {
    let missing = suites.keys().filter(|pack| !references.contains_key(*pack));
    all(missing.map(|pack| {
        Err::<(), _>(Failure::invalid(
            &exercise.join("assessment").join(pack.as_str()),
            format!("unit tests need a reference in solution/{}/", pack.as_str()),
        ))
    }))
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures::{assert_invalid, temp_dir},
        unit_suites,
    };
    use contracts::{MAX_FILES, MAX_SOURCE};
    use std::{fmt::Debug, fs, path::PathBuf};

    type Written<'a> = &'a [(&'a str, &'a [u8])];

    const PYTHON: (&str, &[u8]) = ("solution/python/main.py", b"print(3)\n");
    const UNIT_TEST: (&str, &[u8]) = (
        "assessment/c/hidden/test_calc.c",
        b"void test_add(void) {}\n",
    );

    fn exercise_with(name: &str, files: Written) -> PathBuf {
        let exercise = temp_dir(name);
        for (file, bytes) in files {
            let path = exercise.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        exercise
    }

    fn refused<T: Debug>(exercise: &Path, result: Result<T, Failure>) -> Vec<String> {
        let found = assert_invalid(result);
        let files = found.as_slice().iter().map(|at| {
            let file = at.file.strip_prefix(exercise).unwrap();
            file.to_str().unwrap().to_owned()
        });
        files.collect()
    }

    fn refused_files(name: &str, files: Written) -> Vec<String> {
        let exercise = exercise_with(name, files);
        refused(&exercise, references(&exercise))
    }

    fn unit_check(exercise: &Path) -> Result<(), Failure> {
        let suites = unit_suites(exercise).unwrap();
        unit_references(exercise, &suites, &references(exercise).unwrap())
    }

    #[test]
    fn references_read_per_pack() {
        let exercise = exercise_with(
            "solution-packs",
            &[
                PYTHON,
                ("solution/c/main.c", b"int main(void) {}\n"),
                ("solution/c/lib/sum.c", b"int sum;\n"),
            ],
        );
        let found = references(&exercise).unwrap();
        let listed = found.iter().map(|(pack, files)| {
            let paths = files.iter().map(|file| file.path.as_str()).collect();
            (pack.as_str(), paths)
        });
        assert_eq!(
            listed.collect::<Vec<(&str, Vec<&str>)>>(),
            [
                ("c", vec!["lib/sum.c", "main.c"]),
                ("python", vec!["main.py"])
            ]
        );
        let python = &found[&"python".parse::<Id>().unwrap()];
        assert_eq!(python.iter().next().unwrap().source, "print(3)\n");
    }

    #[test]
    fn missing_solution_is_refused() {
        assert_eq!(refused_files("solution-none", &[]), ["solution"]);
    }

    #[test]
    fn empty_solution_is_refused() {
        let exercise = exercise_with("solution-empty", &[]);
        fs::create_dir(exercise.join(SOLUTION)).unwrap();
        assert_eq!(refused(&exercise, references(&exercise)), ["solution"]);
    }

    #[test]
    fn file_beside_packs_refused() {
        let files = &[PYTHON, ("solution/main.py", b"print(3)\n")];
        assert_eq!(refused_files("solution-loose", files), ["solution/main.py"]);
    }

    #[test]
    fn invalid_pack_name_refused() {
        let files = &[("solution/Python/main.py", b"print(3)\n".as_slice())];
        assert_eq!(refused_files("solution-name", files), ["solution/Python"]);
    }

    #[cfg(unix)]
    #[test]
    fn linked_file_is_refused() {
        let exercise = exercise_with("solution-link", &[PYTHON]);
        let link = exercise.join("solution/python/lib.py");
        std::os::unix::fs::symlink("/etc/passwd", link).unwrap();
        let found = refused(&exercise, references(&exercise));
        assert_eq!(found, ["solution/python/lib.py"]);
    }

    #[cfg(unix)]
    #[test]
    fn linked_solution_refused() {
        let elsewhere = exercise_with("solution-target", &[PYTHON]);
        let exercise = exercise_with("solution-linked", &[]);
        std::os::unix::fs::symlink(elsewhere.join(SOLUTION), exercise.join(SOLUTION)).unwrap();
        assert_eq!(refused(&exercise, references(&exercise)), ["solution"]);
    }

    #[test]
    fn largest_file_accepted() {
        let largest = vec![b'#'; MAX_SOURCE];
        let files = &[("solution/python/main.py", largest.as_slice())];
        references(&exercise_with("solution-largest", files)).unwrap();
    }

    #[test]
    fn oversized_file_refused() {
        let huge = vec![b'#'; MAX_SOURCE + 1];
        let files = &[("solution/python/main.py", huge.as_slice())];
        let found = refused_files("solution-huge", files);
        assert_eq!(found, ["solution/python/main.py"]);
    }

    #[test]
    fn binary_file_refused() {
        let files = &[PYTHON, ("solution/python/data.bin", b"\xff".as_slice())];
        let found = refused_files("solution-binary", files);
        assert_eq!(found, ["solution/python/data.bin"]);
    }

    #[test]
    fn hidden_file_refused() {
        let files = &[PYTHON, ("solution/python/.gitkeep", b"".as_slice())];
        let found = refused_files("solution-hidden", files);
        assert_eq!(found, ["solution/python/.gitkeep"]);
    }

    #[test]
    fn too_many_files_refused() {
        let names: Vec<String> = (0..=MAX_FILES)
            .map(|n| format!("solution/python/m{n}.py"))
            .collect();
        let files: Vec<(&str, &[u8])> = names
            .iter()
            .map(|name| (name.as_str(), b"pass\n".as_slice()))
            .collect();
        assert_eq!(refused_files("solution-many", &files), ["solution/python"]);
        references(&exercise_with("solution-most", &files[1..])).unwrap();
    }

    #[test]
    fn blank_reference_refused() {
        let files = &[("solution/python/main.py", b"".as_slice())];
        assert_eq!(refused_files("solution-blank", files), ["solution/python"]);
    }

    #[test]
    fn every_pack_is_checked() {
        let files = &[
            ("solution/c/.clang-format", b"".as_slice()),
            ("solution/python/main.py", b"".as_slice()),
        ];
        assert_eq!(
            refused_files("solution-every", files),
            ["solution/c/.clang-format", "solution/python"]
        );
    }

    #[test]
    fn unit_pack_needs_reference() {
        let exercise = exercise_with("solution-unit", &[PYTHON, UNIT_TEST]);
        assert_eq!(refused(&exercise, unit_check(&exercise)), ["assessment/c"]);
    }

    #[test]
    fn unit_pack_has_reference() {
        let c = (
            "solution/c/calc.c",
            b"int add(int a, int b) { return a + b; }\n".as_slice(),
        );
        unit_check(&exercise_with("solution-unit-c", &[UNIT_TEST, c])).unwrap();
    }
}
