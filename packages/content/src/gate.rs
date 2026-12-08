//! The single gate every read of an exercise goes through (ADR-0020).

use std::{
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use contracts::{AccountId, Id};

use crate::{Schedule, Sitting, active_release, activity, exercise::exercise_dir};

#[derive(Debug, Clone, Copy)]
pub struct Seat<'a> {
    pub space: &'a Id,
    pub activity: &'a Id,
    pub sitting: Sitting<'a>,
    pub student: AccountId,
}

pub fn activity_exercises(
    course_dir: &Path,
    seat: Seat,
    schedule: &Schedule,
    now: SystemTime,
) -> io::Result<Vec<Id>> {
    let activity = activity(course_dir, seat.activity)?;
    schedule
        .is_open(&activity, now)
        .ok_or_else(|| closed(seat.activity))?;
    Ok(activity.draw(seat).into_iter().cloned().collect())
}

pub fn activity_exercise(
    course_dir: &Path,
    exercise: &Id,
    seat: Seat,
    schedule: &Schedule,
    now: SystemTime,
) -> io::Result<PathBuf> {
    activity_exercises(course_dir, seat, schedule, now)?
        .contains(exercise)
        .ok_or_else(|| closed(exercise))?;
    exercise_dir(&active_release(course_dir)?, exercise)
}

fn closed(id: &Id) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{:?} is closed", id.as_str()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Window,
        fixtures::{ACTIVITY, course_with_activity, student},
    };
    use std::{
        assert_matches,
        time::{Duration, UNIX_EPOCH},
    };

    fn id(value: &str) -> Id {
        value.parse().unwrap()
    }

    fn open() -> Schedule {
        Schedule {
            space: Some(Window {
                opens_at: UNIX_EPOCH,
                closes_at: Some(UNIX_EPOCH + Duration::from_mins(1)),
            }),
            ..Default::default()
        }
    }

    fn on_weekly<T>(read: impl FnOnce(Seat) -> T) -> T {
        let (space, weekly) = (id("log200-a26"), id("weekly"));
        read(Seat {
            space: &space,
            activity: &weekly,
            sitting: Sitting::Space,
            student: student(1),
        })
    }

    fn weekly(course: &Path, exercise: &str, schedule: &Schedule) -> io::Result<PathBuf> {
        on_weekly(|seat| activity_exercise(course, &id(exercise), seat, schedule, UNIX_EPOCH))
    }

    #[test]
    fn open_activity_lists_draw() {
        let course = course_with_activity("gate-draw", ACTIVITY);
        let drawn = on_weekly(|seat| activity_exercises(&course, seat, &open(), UNIX_EPOCH));
        assert_eq!(drawn.unwrap(), [id("a"), id("d"), id("c")]);
    }

    #[test]
    fn closed_activity_lists_nothing() {
        let course = course_with_activity("gate-draw-closed", ACTIVITY);
        let closed = Schedule::default();
        assert_matches!(
            on_weekly(|seat| activity_exercises(&course, seat, &closed, UNIX_EPOCH)),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn drawn_exercise_resolves() {
        let course = course_with_activity("gate-drawn", ACTIVITY);
        assert_eq!(
            weekly(&course, "a", &open()).unwrap(),
            course.join("releases/abc123/exercises/a")
        );
    }

    #[test]
    fn undrawn_exercise_is_denied() {
        let course = course_with_activity("gate-undrawn", ACTIVITY);
        assert_matches!(
            weekly(&course, "b", &open()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn closed_activity_is_denied() {
        let course = course_with_activity("gate-activity-closed", ACTIVITY);
        assert_matches!(
            weekly(&course, "a", &Schedule::default()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }
}
