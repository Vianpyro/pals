//! The unit tests of an exercise, listed so that the judge never parses a test file (ADR-0045)

use std::{collections::BTreeMap, fs, io, path::Path};

use content::{Suite, Suites, TestName, Visibility};
use contracts::Id;

/// A test file's tests in declaration order, or why it is refused, with its line
type Syntax = fn(&str) -> Result<Vec<TestName>, String>;

/// Each pack's suites: `assessment/<pack>/visible/`, then `hidden/`, each in file name order
pub fn unit_suites(exercise: &Path) -> io::Result<BTreeMap<Id, Suites>> {
    let mut packs = BTreeMap::new();
    let entries = match fs::read_dir(exercise.join("assessment")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(packs),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let dir = entry.path();
        let name = entry.file_name();
        let cases = [Visibility::Visible, Visibility::Hidden].map(Visibility::dir);
        if !entry.file_type()?.is_dir() || cases.iter().any(|cases| name == *cases) {
            continue;
        }
        let pack: Id = name
            .to_str()
            .and_then(|name| name.parse().ok())
            .ok_or_else(|| invalid(&dir, "expected a pack directory named [a-z0-9-]+"))?;
        let tests_of =
            syntax(&pack).ok_or_else(|| invalid(&dir, "no unit-test syntax for this pack"))?;
        let suites = Suites::new(pack_suites(&dir, tests_of)?)
            .map_err(|error| invalid(&dir, &error.to_string()))?;
        packs.insert(pack, suites);
    }
    Ok(packs)
}

/// How the publisher finds the tests of each pack it knows
fn syntax(pack: &Id) -> Option<Syntax> {
    match pack.as_str() {
        "c" => Some(c_tests),
        _ => None,
    }
}

fn pack_suites(dir: &Path, tests_of: Syntax) -> io::Result<Vec<Suite>> {
    let mut suites = Vec::new();
    for visibility in [Visibility::Visible, Visibility::Hidden] {
        let mut files = match fs::read_dir(dir.join(visibility.dir())) {
            Ok(entries) => entries.collect::<io::Result<Vec<_>>>()?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        files.sort_by_key(fs::DirEntry::file_name);
        for file in files {
            let path = file.path();
            file.file_type()?
                .is_file()
                .ok_or_else(|| invalid(&path, "not a test file"))?;
            let tests =
                tests_of(&fs::read_to_string(&path)?).map_err(|reason| invalid(&path, &reason))?;
            let name = file
                .file_name()
                .to_str()
                .and_then(|name| name.parse().ok())
                .ok_or_else(|| invalid(&path, "not a valid file name"))?;
            let suite = Suite::new(visibility, name, tests)
                .map_err(|error| invalid(&path, &error.to_string()))?;
            suites.push(suite);
        }
    }
    Ok(suites)
}

/// `void test_<name>(`, `static` or not, starting a line: how Unity's generator finds them
fn c_tests(source: &str) -> Result<Vec<TestName>, String> {
    let mut tests = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let at = |reason: &str| format!("line {}: {reason}", index + 1);
        if line.contains("TEST_IGNORE") {
            return Err(at("an ignored test would be neither passed nor failed"));
        }
        let declaration = line.strip_prefix("static ").unwrap_or(line);
        if declaration
            .strip_prefix("int main")
            .is_some_and(|rest| rest.trim_start().starts_with('('))
        {
            return Err(at("a `main`: the runner writes it"));
        }
        let Some((name, _)) = declaration
            .strip_prefix("void ")
            .filter(|rest| rest.starts_with("test_"))
            .and_then(|rest| rest.split_once('('))
        else {
            continue;
        };
        let test = name
            .trim_end()
            .parse::<TestName>()
            .map_err(|error| at(&error.to_string()))?;
        tests.push(test);
    }
    Ok(tests)
}

fn invalid(path: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {reason}", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, temp_dir};
    use std::path::PathBuf;

    fn exercise_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let exercise = temp_dir(name);
        for (file, text) in files {
            let path = exercise.join("assessment").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        exercise
    }

    fn listed(exercise: &Path) -> Vec<(String, Vec<String>)> {
        unit_suites(exercise).unwrap()[&"c".parse::<Id>().unwrap()]
            .as_slice()
            .iter()
            .map(|suite| {
                let names = suite.tests().iter().map(|test| test.as_str().to_owned());
                (suite.path(), names.collect())
            })
            .collect()
    }

    #[track_caller]
    fn assert_refused(exercise: &Path, quoted: &[&str]) {
        let error = unit_suites(exercise).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{error}");
        for text in quoted {
            assert!(error.to_string().contains(text), "{error}");
        }
    }

    #[test]
    fn tests_listed_in_order() {
        let exercise = exercise_with(
            "suites-order",
            &[
                (
                    "c/hidden/test_b.c",
                    "void test_z(void) {}\nstatic void test_y (void) {}\n",
                ),
                (
                    "c/visible/test_a.c",
                    "void setUp(void) {}\nvoid test_x(void) {\n}\n",
                ),
                ("c/visible/test_0.c", "void test_w(void) {}\n"),
                ("c/shared.h", "int twice(int);\n"),
                ("visible/1.in", "1"),
            ],
        );
        assert_eq!(
            listed(&exercise),
            [
                ("visible/test_0.c".to_owned(), vec!["test_w".to_owned()]),
                ("visible/test_a.c".to_owned(), vec!["test_x".to_owned()]),
                (
                    "hidden/test_b.c".to_owned(),
                    vec!["test_z".to_owned(), "test_y".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn stdio_exercise_has_none() {
        let exercise = exercise_with(
            "suites-stdio",
            &[("visible/1.in", "1"), ("visible/1.out", "1")],
        );
        assert!(unit_suites(&exercise).unwrap().is_empty());
    }

    #[test]
    fn exercise_without_assessment() {
        assert!(unit_suites(&temp_dir("suites-none")).unwrap().is_empty());
    }

    #[test]
    fn refusal_names_file_and_line() {
        for (name, text, line) in [
            (
                "suites-main",
                "void test_a(void) {}\nint main(void) { return 0; }\n",
                "line 2",
            ),
            (
                "suites-ignore",
                "void test_a(void) {\n    TEST_IGNORE();\n}\n",
                "line 2",
            ),
            (
                "suites-name",
                "void test_a(void) {}\nvoid test_a b(void) {}\n",
                "line 2",
            ),
        ] {
            let exercise = exercise_with(name, &[("c/visible/test_x.c", text)]);
            assert_refused(&exercise, &["test_x.c", line]);
        }
    }

    #[test]
    fn file_without_test_is_refused() {
        let exercise = exercise_with(
            "suites-empty",
            &[("c/visible/test_x.c", "void helper(void) {}\n")],
        );
        assert_refused(&exercise, &["test_x.c"]);
    }

    #[test]
    fn name_twice_is_refused() {
        for (name, files, file) in [
            (
                "suites-twice",
                &[(
                    "c/visible/test_x.c",
                    "void test_a(void) {}\nstatic void test_a(void) {}\n",
                )][..],
                "test_x.c",
            ),
            (
                "suites-across",
                &[
                    ("c/visible/test_a.c", "void test_a(void) {}\n"),
                    ("c/hidden/test_b.c", "void test_a(void) {}\n"),
                ][..],
                "test_b.c",
            ),
        ] {
            assert_refused(&exercise_with(name, files), &[file, "test_a"]);
        }
    }

    #[test]
    fn unknown_pack_is_refused() {
        let exercise = exercise_with(
            "suites-java",
            &[("java/visible/SumTest.java", "void test_a() {}\n")],
        );
        assert_refused(&exercise, &["java"]);
    }

    #[test]
    fn pack_without_test_is_refused() {
        let exercise = exercise_with("suites-headers", &[("c/shared.h", "int twice(int);\n")]);
        assert_refused(&exercise, &["c"]);
    }

    #[test]
    fn nested_file_is_refused() {
        let exercise = exercise_with(
            "suites-nested",
            &[("c/visible/more/test_a.c", "void test_a(void) {}\n")],
        );
        assert_refused(&exercise, &["more"]);
    }

    #[test]
    fn invalid_pack_name_is_refused() {
        let exercise = exercise_with(
            "suites-pack-name",
            &[("C/visible/test_a.c", "void test_a(void) {}\n")],
        );
        assert_invalid(unit_suites(&exercise));
    }
}
