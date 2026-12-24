//! Everything that keeps content from being published, found in one pass (ADR-0048)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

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
    let read = all(dirs
        .iter()
        .map(|(id, dir)| read_exercise(dir).map(|exercise| (id.clone(), exercise))));
    let (activities, exercises) = both(activities(content, &dirs), read)?;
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
