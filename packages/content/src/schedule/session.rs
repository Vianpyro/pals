//! End of a session (ADR-0020).

use std::time::SystemTime;

use super::Schedule;
use crate::Activity;

pub fn session_closes_at(activity: &Activity, students: &[Schedule]) -> Option<SystemTime> {
    let mut latest = None;
    for window in students
        .iter()
        .filter_map(|schedule| schedule.window(activity))
    {
        let closes_at = window.closes_at?;
        latest = latest.max(Some(closes_at));
    }
    latest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::g01;
    use crate::schedule::{
        Accommodation, ExtraTime,
        fixtures::{at, between, practice, since, timed},
    };
    use std::{num::NonZeroU32, time::Duration};

    fn group_student() -> Schedule {
        Schedule {
            group: g01(between(100, 200)),
            ..Default::default()
        }
    }

    #[test]
    fn closes_at_last_window() {
        let accommodated = Schedule {
            accommodation: Some(Accommodation {
                extra_time: ExtraTime::Fraction {
                    numerator: 1,
                    denominator: NonZeroU32::new(2).unwrap(),
                },
                start_shift: Duration::ZERO,
            }),
            ..group_student()
        };
        assert_eq!(
            session_closes_at(&timed(2), &[group_student(), accommodated]),
            Some(at(280))
        );
    }

    #[test]
    fn student_without_window_is_ignored() {
        assert_eq!(
            session_closes_at(&practice(), &[Schedule::default(), group_student()]),
            Some(at(200))
        );
    }

    #[test]
    fn no_student_window_means_no_closing() {
        assert_eq!(session_closes_at(&practice(), &[Schedule::default()]), None);
        assert_eq!(session_closes_at(&practice(), &[]), None);
    }

    #[test]
    fn unbounded_window_keeps_it_open() {
        let endless = Schedule {
            group: g01(since(100)),
            ..Default::default()
        };
        assert_eq!(
            session_closes_at(&practice(), &[group_student(), endless]),
            None
        );
    }
}
