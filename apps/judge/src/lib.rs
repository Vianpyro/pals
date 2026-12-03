//! Judging of a submission in a gVisor sandbox (ADR-0002, ADR-0018)

mod choice;
mod errors;
mod judging;
mod kind;
mod pack;
mod queue;
mod report;
mod sandbox;
mod schedule;
mod stdio;
mod submission;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the unit-test runner calls it from is next unit (ADR-0045)"
    )
)]
mod suite;
mod verdict;

pub use choice::{AnswerError, ChoiceKey, Selection, grade, read_choice_key};
pub use judging::{Judged, judge_cases};
pub use kind::JobKind;
pub use pack::{Pack, StdioRunner, UnitRunner, read_packs};
pub use queue::{Job, claim, enqueue_finals, fail, finish, finish_choice, report_case};
pub use report::CaseReport;
pub use sandbox::{Build, BuildFailure, Outcome, run_in_sandbox};
pub use schedule::read_schedule;
pub use stdio::case_verdict;
pub use submission::Submission;
pub use verdict::Verdict;
