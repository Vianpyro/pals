//! The single opening rule (ADR-0020).

mod accommodation;
#[cfg(test)]
mod fixtures;
mod session;
mod window;

pub use accommodation::{Accommodation, ExtraTime, InvalidAccommodation};
pub use session::session_closes_at;
pub use window::Window;

use std::time::{Duration, SystemTime};

use contracts::{AccountId, Id};

use crate::{Activity, Seat, Sitting};

#[derive(Debug, Clone)]
pub struct GroupWindow {
    pub id: Id,
    pub window: Window,
}

#[derive(Debug, Clone, Default)]
pub struct Schedule {
    pub extension: Option<Window>,
    pub group: Option<GroupWindow>,
    pub space: Option<Window>,
    pub accommodation: Option<Accommodation>,
}

impl Schedule {
    pub fn window(&self, activity: &Activity) -> Option<Window> {
        let group = self.group.as_ref().map(|group| group.window);
        let row = self.extension.or(group).or(self.space)?;
        let Some(minutes) = activity.minutes() else {
            return Some(row);
        };
        let length = Duration::from_mins(minutes.get().into());
        Some(match self.accommodation {
            Some(accommodation) => accommodation.apply(row.opens_at, length),
            None => Window {
                opens_at: row.opens_at,
                closes_at: Some(row.opens_at + length),
            },
        })
    }

    pub fn is_open(&self, activity: &Activity, now: SystemTime) -> bool {
        self.window(activity)
            .is_some_and(|window| window.contains(now))
    }

    pub fn has_closed(&self, activity: &Activity, now: SystemTime) -> bool {
        self.window(activity)
            .and_then(|window| window.closes_at)
            .is_some_and(|closes_at| closes_at <= now)
    }

    pub fn seat<'a>(
        &'a self,
        space: &'a Id,
        activity: &'a Id,
        student: AccountId,
    ) -> Option<Seat<'a>> {
        Some(Seat {
            space,
            activity,
            sitting: self.sitting(student)?,
            student,
        })
    }

    pub fn sitting(&self, student: AccountId) -> Option<Sitting<'_>> {
        match (&self.group, &self.space, &self.extension) {
            (Some(group), _, _) => Some(Sitting::Group(&group.id)),
            (None, Some(_), _) => Some(Sitting::Space),
            (None, None, Some(_)) => Some(Sitting::Student(student)),
            (None, None, None) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{at, between, practice, since, timed};
    use super::*;
    use crate::fixtures::{g01, student};
    use std::{assert_matches, num::NonZeroU32, time::Duration};

    fn window(opens: u64, closes: u64) -> Option<Window> {
        Some(between(opens, closes))
    }

    fn half_more_time() -> Option<Accommodation> {
        Some(Accommodation {
            extra_time: ExtraTime::Fraction {
                numerator: 1,
                denominator: NonZeroU32::new(2).unwrap(),
            },
            start_shift: Duration::ZERO,
        })
    }

    #[test]
    fn no_row_no_sitting() {
        assert_matches!(Schedule::default().sitting(student(1)), None);
    }

    #[test]
    fn extension_keeps_its_sitting() {
        let schedule = Schedule {
            extension: window(0, 20),
            group: g01(between(0, 10)),
            space: window(0, 10),
            ..Default::default()
        };
        assert_matches!(schedule.sitting(student(1)), Some(Sitting::Group(id)) if id.as_str() == "g01");
    }

    #[test]
    fn lone_extension_seats_student() {
        let schedule = Schedule {
            extension: window(0, 10),
            ..Default::default()
        };
        assert_matches!(schedule.sitting(student(1)), Some(Sitting::Student(alice)) if alice == student(1));
    }

    #[test]
    fn group_row_seats_its_group() {
        let schedule = Schedule {
            group: g01(between(0, 10)),
            space: window(0, 10),
            ..Default::default()
        };
        assert_matches!(schedule.sitting(student(1)), Some(Sitting::Group(id)) if id.as_str() == "g01");
    }

    #[test]
    fn space_row_seats_the_space() {
        let schedule = Schedule {
            space: window(0, 10),
            ..Default::default()
        };
        assert_matches!(schedule.sitting(student(1)), Some(Sitting::Space));
    }

    #[test]
    fn seat_takes_its_sitting() {
        let (space, weekly) = ("log200".parse().unwrap(), "weekly".parse().unwrap());
        let schedule = Schedule {
            group: g01(between(0, 10)),
            ..Default::default()
        };
        assert_matches!(
            schedule.seat(&space, &weekly, student(1)),
            Some(Seat { sitting: Sitting::Group(id), .. }) if id.as_str() == "g01"
        );
        assert_matches!(Schedule::default().seat(&space, &weekly, student(1)), None);
    }

    #[test]
    fn closed_without_any_window() {
        assert!(!Schedule::default().is_open(&practice(), at(5)));
    }

    #[test]
    fn extension_wins_over_group() {
        let schedule = Schedule {
            extension: window(0, 10),
            group: g01(between(20, 30)),
            ..Default::default()
        };
        assert!(schedule.is_open(&practice(), at(5)));
    }

    #[test]
    fn group_wins_over_space() {
        let schedule = Schedule {
            group: g01(between(20, 30)),
            space: window(0, 10),
            ..Default::default()
        };
        assert!(!schedule.is_open(&practice(), at(5)));
        assert!(schedule.is_open(&practice(), at(25)));
    }

    #[test]
    fn space_applies_without_group() {
        let schedule = Schedule {
            space: window(0, 10),
            ..Default::default()
        };
        assert!(schedule.is_open(&practice(), at(5)));
    }

    #[test]
    fn closed_at_closing_instant() {
        let schedule = Schedule {
            group: g01(between(0, 10)),
            ..Default::default()
        };
        assert!(!schedule.is_open(&practice(), at(10)));
    }

    #[test]
    fn timed_closes_after_minutes() {
        let schedule = Schedule {
            group: g01(since(100)),
            ..Default::default()
        };
        assert!(schedule.is_open(&timed(2), at(219)));
        assert!(schedule.has_closed(&timed(2), at(220)));
    }

    #[test]
    fn timed_ignores_row_closing() {
        let schedule = Schedule {
            space: window(100, 150),
            ..Default::default()
        };
        assert!(schedule.is_open(&timed(2), at(200)));
    }

    #[test]
    fn timed_gets_accommodation() {
        let schedule = Schedule {
            group: g01(since(100)),
            accommodation: half_more_time(),
            ..Default::default()
        };
        assert!(schedule.is_open(&timed(2), at(279)));
        assert!(!schedule.is_open(&timed(2), at(280)));
    }

    #[test]
    fn practice_ignores_accommodation() {
        let schedule = Schedule {
            group: g01(between(100, 200)),
            accommodation: half_more_time(),
            ..Default::default()
        };
        assert!(!schedule.is_open(&practice(), at(220)));
    }

    #[test]
    fn accommodation_adds_to_extension() {
        let schedule = Schedule {
            extension: Some(since(300)),
            group: g01(since(100)),
            accommodation: half_more_time(),
            ..Default::default()
        };
        assert!(schedule.is_open(&timed(2), at(479)));
        assert!(!schedule.is_open(&timed(2), at(480)));
    }

    #[test]
    fn start_shift_delays_opening() {
        let schedule = Schedule {
            group: g01(since(100)),
            accommodation: Some(Accommodation {
                extra_time: ExtraTime::Fixed(Duration::ZERO),
                start_shift: Duration::from_secs(30),
            }),
            ..Default::default()
        };
        assert!(!schedule.is_open(&timed(2), at(110)));
        assert!(schedule.is_open(&timed(2), at(249)));
        assert!(!schedule.is_open(&timed(2), at(250)));
    }

    #[test]
    fn closes_on_time() {
        let schedule = Schedule {
            space: window(10, 20),
            ..Default::default()
        };
        assert!(!schedule.has_closed(&practice(), at(19)));
        assert!(schedule.has_closed(&practice(), at(20)));
    }

    #[test]
    fn extension_delays_close() {
        let schedule = Schedule {
            extension: window(10, 30),
            space: window(10, 20),
            ..Default::default()
        };
        assert!(!schedule.has_closed(&practice(), at(25)));
    }

    #[test]
    fn endless_never_closes() {
        let schedule = Schedule {
            space: Some(since(10)),
            ..Default::default()
        };
        assert!(!schedule.has_closed(&practice(), at(u64::from(u32::MAX))));
        assert!(!Schedule::default().has_closed(&practice(), at(10)));
    }
}
