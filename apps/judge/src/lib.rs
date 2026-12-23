//! Judging of a submission in a gVisor sandbox (ADR-0002, ADR-0018)

mod artifact;
mod choice;
mod errors;
#[cfg(test)]
mod fixtures;
#[cfg(fuzzing)]
pub mod fuzzing;
mod judging;
mod kind;
mod pack;
mod prove;
mod queue;
mod report;
mod sandbox;
mod schedule;
mod sittings;
mod stdio;
mod submission;
mod suite;
mod unit;
mod verdict;

pub use artifact::Artifact;
pub use choice::{AnswerError, ChoiceKey, Selection, grade, read_choice_key};
pub use judging::{Cases, Judged, judge_cases};
pub use kind::JobKind;
pub use pack::{Pack, Runs, StdioRunner, UnitRunner, Unjudgeable, read_packs};
pub use prove::{fix, prove};
pub use queue::{
    Claim, Job, claim, enqueue_finals, fail, finish, finish_choice, finish_tests, leased,
    report_build, report_case, report_test,
};
pub use report::{BuildReport, CaseReport, Reported, TestReport};
pub use sandbox::{Build, BuildFailure, Outcome, run_in_sandbox};
pub use schedule::read_schedule;
pub use sittings::{Pin, Sittings, read_sittings};
pub use stdio::case_verdict;
pub use submission::Submission;
pub use suite::TestResult;
pub use unit::{Tested, Tests, judge_tests};
pub use verdict::Verdict;
