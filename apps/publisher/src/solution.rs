//! The reference solutions of an exercise, read as a student's submission is (ADR-0048)

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use content::Suites;
use contracts::{File, FilePath, Files, Id, InvalidFiles, MAX_FILES, MAX_SOURCE};

use crate::{Failure, failure::all};

const SOLUTION: &str = "solution";

pub(crate) type References = BTreeMap<Id, Files>;

pub(crate) fn references(exercise: &Path) -> Result<References, Failure> {
    let dir = exercise.join(SOLUTION);
    let packs = match fs::symlink_metadata(&dir) {
        Ok(metadata) if metadata.is_dir() => all(sorted_entries(&dir)?.iter().map(reference))?,
        Ok(_) => return Err(Failure::invalid(&dir, "expected a directory")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    if packs.is_empty() {
        return Err(Failure::invalid(
            &dir,
            "a code exercise needs a reference solution in solution/<pack>/",
        ));
    }
    Ok(packs.into_iter().collect())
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

fn reference(entry: &fs::DirEntry) -> Result<(Id, Files), Failure> {
    let dir = entry.path();
    let pack = entry
        .file_name()
        .to_str()
        .and_then(|name| name.parse::<Id>().ok());
    match pack {
        Some(pack) if entry.file_type()?.is_dir() => Ok((pack, pack_files(&dir)?)),
        _ => Err(Failure::invalid(
            &dir,
            "expected a pack directory named [a-z0-9-]+",
        )),
    }
}

fn pack_files(pack: &Path) -> Result<Files, Failure> {
    let paths = walk(pack)?;
    // Checked before reading, so a huge tree is never loaded
    if paths.len() > MAX_FILES {
        return Err(Failure::invalid(pack, InvalidFiles::TooMany));
    }
    let files = all(paths.iter().map(|path| file(pack, path)))?;
    let files = Files::try_from(files).map_err(|error| Failure::invalid(pack, error))?;
    if files.is_blank() {
        return Err(Failure::invalid(pack, "a reference holds no code"));
    }
    Ok(files)
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>, Failure> {
    let found = all(sorted_entries(dir)?.iter().map(|entry| {
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&path)
        } else if kind.is_file() {
            Ok(vec![path])
        } else {
            Err(Failure::invalid(&path, "expected a regular file"))
        }
    }))?;
    Ok(found.into_iter().flatten().collect())
}

fn file(pack: &Path, path: &Path) -> Result<File, Failure> {
    let relative = path.strip_prefix(pack).map_err(io::Error::other)?;
    let path_in_pack = relative
        .to_str()
        .ok_or_else(|| Failure::invalid(path, "not UTF-8"))?
        .parse::<FilePath>()
        .map_err(|error| Failure::invalid(path, error))?;
    if fs::symlink_metadata(path)?.len() > MAX_SOURCE as u64 {
        return Err(Failure::invalid(path, InvalidFiles::TooLarge));
    }
    let source = fs::read_to_string(path).map_err(|error| match error.kind() {
        io::ErrorKind::InvalidData => Failure::invalid(path, "not UTF-8"),
        _ => error.into(),
    })?;
    Ok(File {
        path: path_in_pack,
        source,
    })
}

fn sorted_entries(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures::{assert_invalid, temp_dir},
        unit_suites,
    };
    use std::fmt::Debug;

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
