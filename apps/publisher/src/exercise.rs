//! An exercise read once, so each of its errors is reported once (ADR-0048)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use content::{Family, Manifest, Suites, read_manifest};
use contracts::{Files, Id, VisibleCase};

use crate::{
    AssessmentDigest, ContentDigest, Failure, assessment_digest,
    cases::visible_cases,
    digest::content_digest,
    failure::both,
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
    pub(crate) visible: Vec<VisibleCase>,
    pub(crate) assessment: AssessmentDigest,
    references: References,
    digest: ContentDigest,
}

impl Exercise {
    pub fn references(&self) -> &BTreeMap<Id, Files> {
        &self.references
    }

    pub fn digest(&self) -> &ContentDigest {
        &self.digest
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn suites(&self) -> &BTreeMap<Id, Suites> {
        &self.suites
    }
}

pub(crate) fn read_exercise(dir: &Path) -> Result<Exercise, Failure> {
    let (((statement, ()), (manifest, suites)), (references, assessment)) = both(
        both(
            both(statement(dir), no_import_report(dir)),
            both(read_manifest(dir).map_err(Failure::from), unit_suites(dir)),
        ),
        both(references(dir), assessment_digest(dir)),
    )?;
    let Family::Code(code) = &manifest.family;
    let (visible, ()) = both(
        visible_cases(dir, code, &suites),
        unit_references(dir, &suites, &references),
    )?;
    Ok(Exercise {
        dir: dir.to_path_buf(),
        statement,
        manifest,
        suites,
        visible,
        digest: content_digest(&assessment, &references),
        assessment,
        references,
    })
}
