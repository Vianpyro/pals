//! The single gate every read of an exercise goes through (ADR-0020).

use std::{
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use contracts::{AccountId, Id};

use crate::{Activity, Schedule, Sitting, active_release, activity, exercise::exercise_dir};

#[derive(Debug, Clone, Copy)]
pub struct Seat<'a> {
    pub space: &'a Id,
    pub activity: &'a Id,
    pub sitting: Sitting<'a>,
    pub student: AccountId,
}

pub fn activity_exercise(
    course_dir: &Path,
    exercise: &Id,
    seat: Seat,
    schedule: &Schedule,
    now: SystemTime,
) -> io::Result<PathBuf> {
    let activity = activity(course_dir, seat.activity)?;
    activity
        .draw(seat)
        .contains(&exercise)
        .ok_or_else(|| closed(exercise))?;
    open_exercise(course_dir, exercise, &activity, schedule, now)
}

fn open_exercise(
    course_dir: &Path,
    id: &Id,
    activity: &Activity,
    schedule: &Schedule,
    now: SystemTime,
) -> io::Result<PathBuf> {
    let dir = exercise_dir(&active_release(course_dir)?, id)?;
    schedule.is_open(activity, now).ok_or_else(|| closed(id))?;
    Ok(dir)
}

fn closed(id: &Id) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("exercise {:?} is closed", id.as_str()),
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

    fn weekly(course: &Path, exercise: &str, schedule: &Schedule) -> io::Result<PathBuf> {
        let (space, weekly) = (id("log200-a26"), id("weekly"));
        let seat = Seat {
            space: &space,
            activity: &weekly,
            sitting: Sitting::Space,
            student: student(1),
        };
        activity_exercise(course, &id(exercise), seat, schedule, UNIX_EPOCH)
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
