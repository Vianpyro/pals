//! The single opening rule (ADR-0020).

mod accommodation;
#[cfg(test)]
mod fixtures;
mod session;
mod window;

pub use accommodation::{Accommodation, ExtraTime, InvalidAccommodation};
pub use session::session_closes_at;
pub use window::Window;

use std::time::SystemTime;

use contracts::{AccountId, Id};

use crate::Sitting;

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
    pub mode_applies_accommodation: bool,
}

impl Schedule {
    pub fn window(&self) -> Option<Window> {
        let group = self.group.as_ref().map(|group| group.window);
        let window = self.extension.or(group).or(self.space)?;
        Some(match self.accommodation {
            Some(accommodation) if self.mode_applies_accommodation => accommodation.apply(window),
            _ => window,
        })
    }

    pub fn is_open(&self, now: SystemTime) -> bool {
        self.window().is_some_and(|window| window.contains(now))
    }

    pub fn has_closed(&self, now: SystemTime) -> bool {
        self.window()
            .and_then(|window| window.closes_at)
            .is_some_and(|closes_at| closes_at <= now)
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
    use super::fixtures::{at, between, since};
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
    fn closed_without_any_window() {
        assert!(!Schedule::default().is_open(at(5)));
    }

    #[test]
    fn extension_wins_over_group() {
        let schedule = Schedule {
            extension: window(0, 10),
            group: g01(between(20, 30)),
            ..Default::default()
        };
        assert!(schedule.is_open(at(5)));
    }

    #[test]
    fn group_wins_over_space() {
        let schedule = Schedule {
            group: g01(between(20, 30)),
            space: window(0, 10),
            ..Default::default()
        };
        assert!(!schedule.is_open(at(5)));
        assert!(schedule.is_open(at(25)));
    }

    #[test]
    fn space_applies_without_group() {
        let schedule = Schedule {
            space: window(0, 10),
            ..Default::default()
        };
        assert!(schedule.is_open(at(5)));
    }

    #[test]
    fn closed_at_closing_instant() {
        let schedule = Schedule {
            group: g01(between(0, 10)),
            ..Default::default()
        };
        assert!(!schedule.is_open(at(10)));
    }

    #[test]
    fn accommodation_follows_group() {
        let schedule = Schedule {
            group: g01(between(100, 200)),
            accommodation: half_more_time(),
            mode_applies_accommodation: true,
            ..Default::default()
        };
        assert!(schedule.is_open(at(249)));
        assert!(!schedule.is_open(at(250)));
    }

    #[test]
    fn mode_can_ignore_accommodation() {
        let schedule = Schedule {
            group: g01(between(100, 200)),
            accommodation: half_more_time(),
            ..Default::default()
        };
        assert!(!schedule.is_open(at(220)));
    }

    #[test]
    fn accommodation_adds_to_extension() {
        let schedule = Schedule {
            extension: window(300, 400),
            group: g01(between(100, 200)),
            accommodation: half_more_time(),
            mode_applies_accommodation: true,
            ..Default::default()
        };
        assert!(schedule.is_open(at(449)));
    }

    #[test]
    fn start_shift_delays_opening() {
        let schedule = Schedule {
            group: g01(between(100, 200)),
            accommodation: Some(Accommodation {
                extra_time: ExtraTime::Fixed(Duration::ZERO),
                start_shift: Duration::from_secs(30),
            }),
            mode_applies_accommodation: true,
            ..Default::default()
        };
        assert!(!schedule.is_open(at(110)));
        assert!(schedule.is_open(at(229)));
    }

    #[test]
    fn extra_time_cannot_open_empty_window() {
        let schedule = Schedule {
            group: g01(between(100, 100)),
            accommodation: Some(Accommodation {
                extra_time: ExtraTime::Fixed(Duration::from_mins(1)),
                start_shift: Duration::ZERO,
            }),
            mode_applies_accommodation: true,
            ..Default::default()
        };
        assert!(!schedule.is_open(at(110)));
    }

    #[test]
    fn closes_on_time() {
        let schedule = Schedule {
            space: window(10, 20),
            ..Default::default()
        };
        assert!(!schedule.has_closed(at(19)));
        assert!(schedule.has_closed(at(20)));
    }

    #[test]
    fn extension_delays_close() {
        let schedule = Schedule {
            extension: window(10, 30),
            space: window(10, 20),
            ..Default::default()
        };
        assert!(!schedule.has_closed(at(25)));
    }

    #[test]
    fn endless_never_closes() {
        let schedule = Schedule {
            space: Some(since(10)),
            ..Default::default()
        };
        assert!(!schedule.has_closed(at(u64::from(u32::MAX))));
        assert!(!Schedule::default().has_closed(at(10)));
    }
}
