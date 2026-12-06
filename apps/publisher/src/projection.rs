//! The public projection of a content repository: only what a release may show (ADR-0005)

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use content::{CASES, SUITES};

use crate::{exercises, no_import_report, statement, unit_suites, visible_cases_json};

pub type Projection = BTreeMap<PathBuf, Vec<u8>>;

pub fn projection(content: &Path) -> io::Result<Projection> {
    let mut files = Projection::new();

    for exercise in exercises(content)?.into_values() {
        no_import_report(&exercise)?;
        let file = statement(&exercise)?;
        let published = file.strip_prefix(content).map_err(io::Error::other)?;
        files.insert(published.to_path_buf(), fs::read(&file)?);

        let dir = exercise.strip_prefix(content).map_err(io::Error::other)?;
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
    use content::MANIFEST;

    fn example_content() -> &'static Path {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/content"
        ))
    }

    #[test]
    fn statement_and_cases_are_projected() {
        let files = projection(example_content()).unwrap();
        assert_eq!(
            files.keys().map(PathBuf::as_path).collect::<Vec<_>>(),
            [
                Path::new("exercises/sum/cases.json"),
                Path::new("exercises/sum/statement.md")
            ]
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
        let content = crate::fixtures::temp_dir("projection-units");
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
