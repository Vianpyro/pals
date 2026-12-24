//! Active release reader and the single opening rule.

mod activity;
pub mod assessment;
mod catalog;
mod course;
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
mod visibility;

pub use activity::{Activity, Sitting, activity};
pub use catalog::activities;
pub use course::{COURSE, Course, Locale, read_course};
pub use diagnostics::{Diagnostic, Diagnostics, Position};
pub use gate::{ListedExercise, Seat, activity_exercise, activity_exercises};
pub use grade::Final;
pub use manifest::{
    Code, Compare, Family, MANIFEST, Manifest, Tag, TimeLimit, Tolerance, VisibleCases,
    read_manifest,
};
pub use release::{
    CASES, InvalidRevision, PUBLIC_MANIFEST, PublicManifest, Release, Revision, SUITES,
    published_cases, published_suites,
};
pub use schedule::{
    Accommodation, ExtraTime, GroupWindow, InvalidAccommodation, InvalidScheduleRow, Schedule,
    ScheduleRow, Window, session_closes_at,
};
pub use suites::{InvalidSuite, InvalidSuites, InvalidTestName, Suite, Suites, TestName};
pub use title::Title;
pub use visibility::Visibility;

#[cfg(test)]
mod fixtures;
