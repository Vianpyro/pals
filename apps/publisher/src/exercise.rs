//! An exercise read once, so each of its errors is reported once (ADR-0048)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use content::{Family, Manifest, Suites, read_manifest};
use contracts::{Id, VisibleCase};

use crate::{
    Failure,
    cases::visible_cases,
    failure::both,
    no_import_report,
    solution::{references, unit_references},
    statement, unit_suites,
};

#[derive(Debug)]
pub(crate) struct Exercise {
    pub(crate) dir: PathBuf,
    pub(crate) statement: PathBuf,
    pub(crate) manifest: Manifest,
    pub(crate) suites: BTreeMap<Id, Suites>,
    pub(crate) visible: Vec<VisibleCase>,
}

pub(crate) fn read_exercise(dir: &Path) -> Result<Exercise, Failure> {
    let (((statement, ()), (manifest, suites)), references) = both(
        both(
            both(statement(dir), no_import_report(dir)),
            both(read_manifest(dir).map_err(Failure::from), unit_suites(dir)),
        ),
        references(dir),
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
    })
}
