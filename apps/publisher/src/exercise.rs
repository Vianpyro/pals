//! An exercise read once, so each of its errors is reported once (ADR-0048)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use content::{
    COURSE, Course, Diagnostic, Diagnostics, Family, MANIFEST, Manifest, Suites, read_manifest,
};
use contracts::{Files, Id};

use crate::{
    AssessmentDigest, ContentDigest, Failure, assessment_digest,
    cases::{Visible, cases, visible_cases},
    digest::content_digest,
    failure::both,
    generators::{Generators, all_used, generators},
    no_import_report,
    solution::{References, references, unit_references},
    statement, unit_suites,
};

#[derive(Debug)]
pub struct Exercise {
    pub(crate) dir: PathBuf,
    pub(crate) statement: PathBuf,
    pub(crate) manifest: Manifest,
    pub(crate) suites: BTreeMap<Id, Suites>,
    pub(crate) visible: Vec<Visible>,
    pub(crate) assessment: AssessmentDigest,
    references: References,
    generators: Generators,
    digest: ContentDigest,
}

impl Exercise {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn suites(&self) -> &BTreeMap<Id, Suites> {
        &self.suites
    }

    pub fn references(&self) -> &BTreeMap<Id, Files> {
        &self.references
    }

    pub fn generators(&self) -> &Generators {
        &self.generators
    }

    pub fn digest(&self) -> &ContentDigest {
        &self.digest
    }
}

/// Without its course, which has its own error, an exercise's tags are not checked
pub(crate) fn read_exercise(dir: &Path, course: Option<&Course>) -> Result<Exercise, Failure> {
    let (((statement, ()), (manifest, suites)), ((references, generators), assessment)) = both(
        both(
            both(statement(dir), no_import_report(dir)),
            both(read_manifest(dir).map_err(Failure::from), unit_suites(dir)),
        ),
        both(
            both(references(dir), generators(dir)),
            assessment_digest(dir),
        ),
    )?;
    let Family::Code(code) = &manifest.family;
    let known = course.map_or(Ok(()), |course| known_tags(dir, &manifest, course));
    let ((), (cases, ())) = both(
        known.map_err(Failure::from),
        both(
            cases(dir, code, &suites),
            unit_references(dir, &suites, &references),
        ),
    )?;
    let ((), visible) = both(
        all_used(dir, &generators, &cases),
        visible_cases(dir, cases),
    )?;
    Ok(Exercise {
        dir: dir.to_path_buf(),
        statement,
        manifest,
        suites,
        visible,
        digest: content_digest(&assessment, &references, &generators),
        assessment,
        generators,
        references,
    })
}

fn known_tags(dir: &Path, manifest: &Manifest, course: &Course) -> Result<(), Diagnostics> {
    let unknown = manifest
        .tags
        .iter()
        .filter(|tag| !course.tags.contains_key(&tag.id));
    let found = unknown.map(|tag| Diagnostic {
        file: dir.join(MANIFEST),
        at: Some(tag.at),
        message: format!("no tag {} in {COURSE}", tag.id.as_str()),
    });
    Diagnostics::check(found.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::content_with_sum;
    use std::fs;

    #[test]
    fn exercise_keeps_its_suites() {
        let sum = content_with_sum("exercise-suites").join("exercises/sum");
        for (path, text) in [
            (
                "assessment/c/visible/test_sum.c",
                "void test_sum(void) {}\n",
            ),
            ("solution/c/main.c", "int sum;\n"),
        ] {
            let file = sum.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let exercise = read_exercise(&sum, None).unwrap();
        let packs: Vec<_> = exercise.suites().keys().map(Id::as_str).collect();
        assert_eq!(packs, ["c"]);
    }
}
