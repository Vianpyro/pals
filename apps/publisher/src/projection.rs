//! The public projection of a content repository: only what a release may show (ADR-0005)

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use content::{CASES, PUBLIC_MANIFEST, PublicManifest, SUITES};
use contracts::Id;

use crate::Exercise;

pub type Projection = BTreeMap<PathBuf, Vec<u8>>;

pub(crate) fn projection(
    content: &Path,
    activities: Projection,
    exercises: &BTreeMap<Id, Exercise>,
) -> io::Result<Projection> {
    let mut files = activities;
    for exercise in exercises.values() {
        files.extend(exercise_files(content, exercise)?);
    }
    Ok(files)
}

fn exercise_files(content: &Path, exercise: &Exercise) -> io::Result<Projection> {
    let dir = exercise
        .dir
        .strip_prefix(content)
        .map_err(io::Error::other)?;
    let statement = exercise
        .statement
        .strip_prefix(content)
        .map_err(io::Error::other)?;
    let manifest = PublicManifest::from(&exercise.manifest);
    let mut files = Projection::from([
        (statement.to_path_buf(), fs::read(&exercise.statement)?),
        (dir.join(PUBLIC_MANIFEST), serde_json::to_vec(&manifest)?),
        (dir.join(CASES), serde_json::to_vec(&exercise.visible)?),
    ]);
    if !exercise.suites.is_empty() {
        files.insert(dir.join(SUITES), serde_json::to_vec(&exercise.suites)?);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Failure,
        fixtures::{assert_invalid, content_with_sum, temp_dir},
        validate,
    };
    use content::MANIFEST;

    fn projected(content: &Path) -> Result<Projection, Failure> {
        validate(content).map(|validated| validated.projection)
    }

    fn example_content() -> &'static Path {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/content"
        ))
    }

    #[test]
    fn activities_and_cases_projected() {
        let files = projected(example_content()).unwrap();
        let exercises = [
            "coins",
            "knapsack",
            "meetings",
            "occurrences",
            "primes",
            "sum",
        ];
        let expected = ["activities/algorithms.toml", "activities/sum.toml"]
            .map(PathBuf::from)
            .into_iter()
            .chain(exercises.iter().flat_map(|id| {
                ["cases.json", "exercise.json", "statement.md"]
                    .map(|file| Path::new("exercises").join(id).join(file))
            }))
            .collect::<Vec<_>>();
        assert_eq!(files.into_keys().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn every_exercise_is_checked() {
        let content = content_with_sum("projection-every");
        fs::create_dir_all(content.join("activities")).unwrap();
        fs::remove_file(content.join("exercises/sum/statement.md")).unwrap();
        let product = content.join("exercises/product");
        fs::create_dir_all(&product).unwrap();
        fs::write(product.join(MANIFEST), "title = 3\n[code]\n").unwrap();
        let found = assert_invalid(projected(&content));
        let files = found
            .as_slice()
            .iter()
            .map(|at| at.file.strip_prefix(&content).unwrap());
        assert_eq!(
            files.collect::<Vec<_>>(),
            [
                Path::new("exercises/product"),
                Path::new("exercises/product/exercise.toml"),
                Path::new("exercises/product/solution"),
                Path::new("exercises/sum"),
            ]
        );
    }

    #[test]
    fn only_the_title_is_published() {
        let content = content_with_sum("projection-title");
        fs::write(
            content.join("exercises/sum").join(MANIFEST),
            "title = \"Somme\"\ntags = [\"overflow\"]\n[code]\n",
        )
        .unwrap();
        fs::create_dir_all(content.join("activities")).unwrap();
        assert_eq!(
            projected(&content).unwrap()[Path::new("exercises/sum/exercise.json")],
            br#"{"title":"Somme"}"#
        );
    }

    #[test]
    fn example_publishes_its_visible_cases() {
        let files = projected(example_content()).unwrap();
        assert_eq!(
            files[Path::new("exercises/sum/cases.json")],
            r#"[{"title":"Deux entiers positifs","input":"3 5\n","expected":"8\n"},{"title":"Deux entiers négatifs","input":"-3 -5\n","expected":"-8\n"}]"#.as_bytes()
        );
    }

    #[test]
    fn unit_tests_are_published() {
        let content = temp_dir("projection-units");
        fs::create_dir_all(content.join("activities")).unwrap();
        let exercise = content.join("exercises/calc");
        fs::create_dir_all(exercise.join("assessment/c/hidden")).unwrap();
        fs::write(exercise.join("statement.md"), "# Calc").unwrap();
        fs::write(exercise.join(MANIFEST), "title = \"Calc\"\n[code]\n").unwrap();
        fs::create_dir_all(exercise.join("solution/c")).unwrap();
        fs::write(exercise.join("solution/c/calc.c"), "int add;\n").unwrap();
        fs::write(
            exercise.join("assessment/c/hidden/test_calc.c"),
            "void test_add(void) {}\n",
        )
        .unwrap();
        let files = projected(&content).unwrap();
        assert_eq!(
            files[Path::new("exercises/calc/suites.json")],
            br#"{"c":[{"visibility":"hidden","file":"test_calc.c","tests":["test_add"]}]}"#
        );
        assert_eq!(files[Path::new("exercises/calc/cases.json")], b"[]");
    }
}
