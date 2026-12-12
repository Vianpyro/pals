//! The public projection of a content repository: only what a release may show (ADR-0005)

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use content::{CASES, PUBLIC_MANIFEST, PublicManifest, SUITES, read_manifest};

use crate::{activities, exercises, no_import_report, statement, unit_suites, visible_cases_json};

pub type Projection = BTreeMap<PathBuf, Vec<u8>>;

pub fn projection(content: &Path) -> io::Result<Projection> {
    let exercises = exercises(content)?;
    let mut files = activities(content, &exercises)?;

    for exercise in exercises.into_values() {
        no_import_report(&exercise)?;
        let file = statement(&exercise)?;
        let published = file.strip_prefix(content).map_err(io::Error::other)?;
        files.insert(published.to_path_buf(), fs::read(&file)?);

        let dir = exercise.strip_prefix(content).map_err(io::Error::other)?;
        let manifest = PublicManifest::from(read_manifest(&exercise)?);
        files.insert(
            dir.join(PUBLIC_MANIFEST),
            serde_json::to_vec(&manifest).map_err(io::Error::other)?,
        );

        let suites = unit_suites(&exercise)?;
        files.insert(dir.join(CASES), visible_cases_json(&exercise, &suites)?);

        if !suites.is_empty() {
            let json = serde_json::to_vec(&suites).map_err(io::Error::other)?;
            files.insert(dir.join(SUITES), json);
        }
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{content_with_sum, temp_dir};
    use content::MANIFEST;

    fn example_content() -> &'static Path {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/content"
        ))
    }

    #[test]
    fn activities_and_cases_projected() {
        let files = projection(example_content()).unwrap();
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
    fn only_the_title_is_published() {
        let content = content_with_sum("projection-title");
        fs::write(
            content.join("exercises/sum").join(MANIFEST),
            "title = \"Somme\"\ntags = [\"overflow\"]\n[code]\n",
        )
        .unwrap();
        fs::create_dir_all(content.join("activities")).unwrap();
        assert_eq!(
            projection(&content).unwrap()[Path::new("exercises/sum/exercise.json")],
            br#"{"title":"Somme"}"#
        );
    }

    #[test]
    fn example_publishes_its_visible_cases() {
        let files = projection(example_content()).unwrap();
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
        fs::write(
            exercise.join("assessment/c/hidden/test_calc.c"),
            "void test_add(void) {}\n",
        )
        .unwrap();
        let files = projection(&content).unwrap();
        assert_eq!(
            files[Path::new("exercises/calc/suites.json")],
            br#"{"c":[{"visibility":"hidden","file":"test_calc.c","tests":["test_add"]}]}"#
        );
        assert_eq!(files[Path::new("exercises/calc/cases.json")], b"[]");
    }
}
