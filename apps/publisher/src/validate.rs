//! Everything that keeps content from being published, found in one pass (ADR-0048)

use std::path::Path;

use crate::{
    AssessmentDigest, Failure, Projection, assessment_digest, exercises, failure::both, projection,
};

/// Content checked whole: only `validate` makes one, so only checked content is published
#[derive(Debug)]
pub struct Validated {
    pub(crate) projection: Projection,
    pub(crate) assessment: AssessmentDigest,
}

pub fn validate(content: &Path) -> Result<Validated, Failure> {
    let exercises = exercises(content)?;
    let (projection, assessment) = both(
        projection(content, &exercises),
        assessment_digest(content, &exercises),
    )?;
    Ok(Validated {
        projection,
        assessment,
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
}
