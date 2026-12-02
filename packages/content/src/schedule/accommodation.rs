use std::{error::Error, fmt, num::NonZeroU32, time::Duration};

use super::Window;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraTime {
    Fraction {
        numerator: u32,
        denominator: NonZeroU32,
    },
    Fixed(Duration),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accommodation {
    pub extra_time: ExtraTime,
    pub start_shift: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidAccommodation;

impl fmt::Display for InvalidAccommodation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid accommodation: expected one non-negative extra time and start shift")
    }
}

impl Error for InvalidAccommodation {}

impl Accommodation {
    pub fn from_columns(
        extra_numerator: Option<i32>,
        extra_denominator: Option<i32>,
        extra_fixed_secs: Option<i64>,
        start_shift_secs: Option<i64>,
    ) -> Result<Self, InvalidAccommodation> {
        let secs = |secs: i64| {
            u64::try_from(secs)
                .map(Duration::from_secs)
                .map_err(|_| InvalidAccommodation)
        };
        let extra_time = match (extra_numerator, extra_denominator, extra_fixed_secs) {
            (Some(numerator), Some(denominator), None) => ExtraTime::Fraction {
                numerator: u32::try_from(numerator).map_err(|_| InvalidAccommodation)?,
                denominator: u32::try_from(denominator)
                    .ok()
                    .and_then(NonZeroU32::new)
                    .ok_or(InvalidAccommodation)?,
            },
            (None, None, Some(fixed)) => ExtraTime::Fixed(secs(fixed)?),
            _ => return Err(InvalidAccommodation),
        };
        Ok(Self {
            extra_time,
            start_shift: secs(start_shift_secs.ok_or(InvalidAccommodation)?)?,
        })
    }

    pub(super) fn apply(&self, window: Window) -> Window {
        // Modes that apply accomodations are timed: a window without a closing has nothing to extend
        let Some(length) = window.length().filter(|length| !length.is_zero()) else {
            return window;
        };

        let extra = match self.extra_time {
            ExtraTime::Fraction {
                numerator,
                denominator,
            } => length * numerator / denominator.get(),
            ExtraTime::Fixed(extra) => extra,
        };

        Window {
            opens_at: window.opens_at + self.start_shift,
            closes_at: window
                .closes_at
                .map(|closes_at| closes_at + self.start_shift + extra),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::fixtures::{between, since};

    fn fraction(numerator: u32, denominator: u32) -> ExtraTime {
        ExtraTime::Fraction {
            numerator,
            denominator: NonZeroU32::new(denominator).unwrap(),
        }
    }

    #[test]
    fn fraction_row_becomes_fraction() {
        let expected = Accommodation {
            extra_time: fraction(1, 3),
            start_shift: Duration::from_mins(10),
        };
        assert_eq!(
            Accommodation::from_columns(Some(1), Some(3), None, Some(600)),
            Ok(expected)
        );
    }

    #[test]
    fn fixed_row_becomes_fixed() {
        let expected = Accommodation {
            extra_time: ExtraTime::Fixed(Duration::from_mins(90)),
            start_shift: Duration::ZERO,
        };
        assert_eq!(
            Accommodation::from_columns(None, None, Some(5400), Some(0)),
            Ok(expected)
        );
    }

    #[test]
    fn invalid_rows_are_refused() {
        for (numerator, denominator, fixed, shift) in [
            (None, None, None, Some(0)),
            (Some(1), Some(3), Some(1), Some(0)),
            (Some(1), None, None, Some(0)),
            (None, Some(3), Some(1), Some(0)),
            (Some(1), Some(0), None, Some(0)),
            (Some(-1), Some(3), None, Some(0)),
            (Some(1), Some(-3), None, Some(0)),
            (None, None, Some(-1), Some(0)),
            (Some(1), Some(3), None, Some(-1)),
            (Some(1), Some(3), None, None),
        ] {
            assert_eq!(
                Accommodation::from_columns(numerator, denominator, fixed, shift),
                Err(InvalidAccommodation)
            );
        }
    }

    #[test]
    fn one_third_of_two_hours_is_forty_minutes() {
        let accommodation = Accommodation {
            extra_time: fraction(1, 3),
            start_shift: Duration::ZERO,
        };
        assert_eq!(accommodation.apply(between(0, 7200)), between(0, 9600));
    }

    #[test]
    fn fixed_time_moves_only_closing() {
        let accommodation = Accommodation {
            extra_time: ExtraTime::Fixed(Duration::from_mins(1)),
            start_shift: Duration::ZERO,
        };
        assert_eq!(accommodation.apply(between(100, 200)), between(100, 260));
    }

    #[test]
    fn fraction_uses_unshifted_length() {
        let accommodation = Accommodation {
            extra_time: fraction(1, 10),
            start_shift: Duration::from_secs(30),
        };
        assert_eq!(accommodation.apply(between(100, 200)), between(130, 240));
    }

    #[test]
    fn window_without_closing_is_left_as_is() {
        let accommodation = Accommodation {
            extra_time: fraction(1, 2),
            start_shift: Duration::from_secs(30),
        };
        assert_eq!(accommodation.apply(since(100)), since(100));
    }
}
