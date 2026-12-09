//! An activity's grade, out of 100, from the slots its student solved (ADR-0044)

use std::num::NonZeroU32;

use contracts::CaseVerdict;

/// A student's final submission for one drawn exercise
#[derive(Debug)]
pub enum Final {
    Missing,
    Pending,
    Failed,
    Judged(Vec<CaseVerdict>),
    Scored(u8),
}

#[derive(Debug, PartialEq)]
pub enum Grade {
    /// Practice: no grading rule, so no final submission (ADR-0044)
    Ungraded,
    /// No final submission at all: maybe excused, so never a 0
    Absent,
    /// A final is still queued, or the judge failed it (ADR-0043)
    Pending,
    /// Out of 100
    Graded(f64),
}

// Checked when the activity is read: a scale holds one grade per number of slots solved, points one weight per slot
#[derive(Debug)]
pub(crate) enum Grading {
    Practice,
    Scale(Vec<u8>),
    Points(Vec<NonZeroU32>),
}

impl Grading {
    /// `solved` holds one entry per slot, in slot order
    pub(crate) fn grade(&self, solved: &[bool]) -> Grade {
        match self {
            Grading::Practice => Grade::Ungraded,
            Grading::Scale(scale) => {
                let count = solved.iter().filter(|solved| **solved).count();
                Grade::Graded(scale[count].into())
            }
            Grading::Points(points) => {
                let worth = |points: &NonZeroU32| f64::from(points.get());
                let total: f64 = points.iter().map(worth).sum();
                let earned: f64 = points
                    .iter()
                    .zip(solved)
                    .filter(|(_, solved)| **solved)
                    .map(|(points, _)| worth(points))
                    .sum();
                Grade::Graded(earned * 100.0 / total)
            }
        }
    }
}

pub(crate) fn solves(verdicts: &[CaseVerdict]) -> bool {
    !verdicts.is_empty()
        && verdicts
            .iter()
            .all(|verdict| *verdict == CaseVerdict::Passed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use CaseVerdict::{Passed, WrongAnswer};

    fn scale() -> Grading {
        Grading::Scale(vec![0, 50, 90, 100])
    }

    fn points(points: [u32; 3]) -> Grading {
        Grading::Points(
            points
                .map(|points| NonZeroU32::new(points).unwrap())
                .to_vec(),
        )
    }

    #[test]
    fn scale_follows_count_solved() {
        assert_eq!(scale().grade(&[false, false, false]), Grade::Graded(0.0));
        assert_eq!(scale().grade(&[false, true, false]), Grade::Graded(50.0));
        assert_eq!(scale().grade(&[true, false, true]), Grade::Graded(90.0));
        assert_eq!(scale().grade(&[true, true, true]), Grade::Graded(100.0));
    }

    #[test]
    fn points_are_a_share_of_100() {
        assert_eq!(
            points([1, 1, 2]).grade(&[true, false, true]),
            Grade::Graded(75.0)
        );
        assert_eq!(points([1, 1, 1]).grade(&[false; 3]), Grade::Graded(0.0));
        assert_eq!(points([3, 3, 3]).grade(&[true; 3]), Grade::Graded(100.0));
    }

    #[test]
    fn practice_is_never_graded() {
        assert_eq!(Grading::Practice.grade(&[true]), Grade::Ungraded);
    }

    #[test]
    fn failed_hidden_case_unsolved() {
        assert!(solves(&[Passed, Passed]));
        assert!(!solves(&[Passed, WrongAnswer]));
    }

    #[test]
    fn no_verdict_is_not_solved() {
        assert!(!solves(&[]));
    }
}
