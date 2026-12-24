//! Everything that keeps content from being published, found in one pass (ADR-0048)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use content::read_course;
use contracts::Id;

use crate::{
    Exercise, Failure, Projection, activities, exercises,
    failure::{all, both},
    read_exercise,
};

/// Content checked whole: only `validate` makes one, so only checked content is published
#[derive(Debug)]
pub struct Validated {
    pub(crate) content: PathBuf,
    pub(crate) activities: Projection,
    pub(crate) exercises: BTreeMap<Id, Exercise>,
}

impl Validated {
    pub fn exercises(&self) -> &BTreeMap<Id, Exercise> {
        &self.exercises
    }
}

pub fn validate(content: &Path) -> Result<Validated, Failure> {
    let dirs = exercises(content)?;
    let course = read_course(content).map_err(Failure::from);
    let read = all(dirs.iter().map(|(id, dir)| {
        read_exercise(dir, course.as_ref().ok()).map(|exercise| (id.clone(), exercise))
    }));
    let (_, (activities, exercises)) = both(course, both(activities(content, &dirs), read))?;
    Ok(Validated {
        content: content.to_path_buf(),
        activities,
        exercises: exercises.into_iter().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, content_with_sum};
    use content::{COURSE, Diagnostics, MANIFEST};
    use std::{fs, path::Path};

    fn example_content() -> &'static Path {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/content"
        ))
    }

    #[test]
    fn exercise_keeps_generators() {
        let validated = validate(example_content()).unwrap();
        let meetings = &validated.exercises()[&"meetings".parse().unwrap()];
        let names: Vec<_> = meetings.generators().keys().map(Id::as_str).collect();
        assert_eq!(names, ["random"]);
    }

    #[test]
    fn example_content_is_valid() {
        validate(example_content()).unwrap();
    }

    #[test]
    fn missing_manifest_is_named_once() {
        let content = content_with_sum("validate-manifest");
        fs::create_dir_all(content.join("activities")).unwrap();
        let manifest = content.join("exercises/sum/exercise.toml");
        fs::remove_file(&manifest).unwrap();
        let found = assert_invalid(validate(&content));
        let files = found.as_slice().iter().map(|at| at.file.clone());
        assert_eq!(files.collect::<Vec<_>>(), [manifest]);
    }

    fn places(content: &Path, found: &Diagnostics) -> Vec<String> {
        let prefix = format!("{}/", content.display());
        found
            .as_slice()
            .iter()
            .map(|found| found.to_string().replace(&prefix, ""))
            .collect()
    }

    fn content_with_tags(name: &str) -> PathBuf {
        let content = content_with_sum(name);
        fs::create_dir_all(content.join("activities")).unwrap();
        let course = "locale = \"fr\"\n[tags]\ngreedy = \"Gloutons\"\n";
        fs::write(content.join(COURSE), course).unwrap();
        let manifest = "title = \"Somme\"\ntags = [\"gredy\", \"greedy\", \"sums\"]\n[code]\n";
        fs::write(content.join("exercises/sum").join(MANIFEST), manifest).unwrap();
        content
    }

    #[test]
    fn unknown_tags_are_named() {
        let content = content_with_tags("validate-tags");
        let found = assert_invalid(validate(&content));
        assert_eq!(
            places(&content, &found),
            [
                "exercises/sum/exercise.toml:2:9: no tag gredy in course.toml",
                "exercises/sum/exercise.toml:2:28: no tag sums in course.toml",
            ]
        );
    }

    #[test]
    fn tag_findings_join_cases() {
        let content = content_with_tags("validate-tags-cases");
        fs::remove_file(content.join("exercises/sum/assessment/hidden/big.in")).unwrap();
        let found = assert_invalid(validate(&content));
        let files: Vec<_> = found.as_slice().iter().map(|at| at.file.clone()).collect();
        let sum = content.join("exercises/sum");
        assert!(files.contains(&sum.join(MANIFEST)), "{files:?}");
        assert!(
            files
                .iter()
                .any(|file| file.starts_with(sum.join("assessment")))
        );
    }

    // Without a vocabulary, every tag would be reported as unknown
    #[test]
    fn missing_course_is_named_once() {
        let content = content_with_tags("validate-course");
        fs::remove_file(content.join(COURSE)).unwrap();
        let found = assert_invalid(validate(&content));
        let files = found.as_slice().iter().map(|at| at.file.clone());
        assert_eq!(files.collect::<Vec<_>>(), [content.join(COURSE)]);
    }

    #[test]
    fn missing_course_hides_no_error() {
        let content = content_with_tags("validate-course-both");
        let sum = content.join("exercises/sum");
        fs::remove_file(content.join(COURSE)).unwrap();
        fs::remove_file(sum.join("statement.md")).unwrap();
        let found = assert_invalid(validate(&content));
        let files = found.as_slice().iter().map(|at| at.file.clone());
        assert_eq!(files.collect::<Vec<_>>(), [content.join(COURSE), sum]);
    }

    #[cfg(unix)]
    #[test]
    fn digest_findings_join_projection() {
        let content = content_with_sum("validate-both");
        fs::create_dir_all(content.join("activities")).unwrap();
        let sum = content.join("exercises/sum");
        fs::remove_file(sum.join("statement.md")).unwrap();
        std::os::unix::fs::symlink(std::env::temp_dir(), sum.join("assessment/c")).unwrap();
        let found = assert_invalid(validate(&content));
        let files = found.as_slice().iter().map(|at| at.file.clone());
        assert_eq!(
            files.collect::<Vec<_>>(),
            [sum.clone(), sum.join("assessment/c")]
        );
    }

    #[test]
    fn references_are_exposed() {
        let content = content_with_sum("validate-references");
        fs::create_dir_all(content.join("activities")).unwrap();
        let validated = validate(&content).unwrap();
        let sum = &validated.exercises()[&"sum".parse().unwrap()];
        let files = sum.references().iter().flat_map(|(pack, files)| {
            files
                .iter()
                .map(move |file| (pack.as_str(), file.path.as_str(), file.source.as_str()))
        });
        assert_eq!(
            files.collect::<Vec<_>>(),
            [("python", "main.py", "print(3)\n")]
        );
    }
}
