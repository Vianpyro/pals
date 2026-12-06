//! Active release reader and the single opening rule.

pub mod assessment;
mod cases;
mod catalog;
mod contest;
mod diagnostics;
mod errors;
mod exercise;
mod gate;
mod grade;
mod manifest;
mod release;
mod reserved;
mod schedule;
mod suites;
mod title;

pub use cases::{Case, MAX_CASE_FILE, Visibility, read_cases, visible_cases};
pub use catalog::exercises;
pub use contest::{Contest, Sitting, Slot, contest};
pub use diagnostics::{Diagnostic, Diagnostics, Position};
pub use gate::{Seat, accessible_exercise, contest_exercise};
pub use grade::{Final, contest_grade};
pub use manifest::{Code, Compare, Family, MANIFEST, Manifest, VisibleCases, read_manifest};
pub use release::{CASES, SUITES, active_release, published_cases, published_suites};
pub use schedule::{
    Accommodation, ExtraTime, GroupWindow, InvalidAccommodation, Schedule, Window,
    session_closes_at,
};
pub use suites::{InvalidSuite, InvalidSuites, InvalidTestName, Suite, Suites, TestName};
pub use title::Title;

#[cfg(test)]
mod fixtures;
