//! Validation, public projection and releases of a course's content (ADR-0005)

mod activities;
mod assessment;
mod cases;
mod digest;
mod exercise;
mod exercises;
mod failure;
mod generators;
mod import_report;
mod program;
mod projection;
mod proof;
mod release;
mod solution;
mod statement;
mod suites;
mod validate;

pub use activities::activities;
pub use assessment::AssessmentDigest;
use assessment::assessment_digest;
pub use digest::{ContentDigest, DataDigest};
pub use exercise::Exercise;
use exercise::read_exercise;
pub use exercises::exercises;
pub use failure::Failure;
pub use generators::{Generator, Generators};
pub use import_report::no_import_report;
pub use projection::Projection;
use projection::exercise_files;
pub use proof::{Admitted, GeneratedDigests, PackDigest, Proof};
pub use release::publish;
pub use solution::{References, references};
pub use statement::statement;
pub use suites::unit_suites;
pub use validate::{Validated, validate};

#[cfg(test)]
mod fixtures;
