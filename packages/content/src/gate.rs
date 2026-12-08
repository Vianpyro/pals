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

pub fn accessible_exercise(
    course_dir: &Path,
    id: &Id,
    schedule: &Schedule,
    now: SystemTime,
) -> io::Result<PathBuf> {
    let activity = activity(course_dir, id)?;
    open_exercise(course_dir, id, &activity, schedule, now)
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
        fixtures::{ACTIVITY, course_with_activity, student, temp_dir},
    };
    use std::{
        assert_matches, fs,
        time::{Duration, UNIX_EPOCH},
    };

    fn course_with_sum(name: &str) -> PathBuf {
        let course = temp_dir(name);
        fs::write(course.join("current"), "abc123").unwrap();
        fs::create_dir_all(course.join("releases/abc123/exercises/sum")).unwrap();
        fs::create_dir_all(course.join("releases/abc123/activities")).unwrap();
        let practice = "title = \"Sum\"\n[[slots]]\npool = [\"sum\"]\n";
        fs::write(course.join("releases/abc123/activities/sum.toml"), practice).unwrap();
        course
    }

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
    fn open_exercise_resolves() {
        let course = course_with_sum("gate-open");
        assert_eq!(
            accessible_exercise(&course, &id("sum"), &open(), UNIX_EPOCH).unwrap(),
            course.join("releases/abc123/exercises/sum")
        );
    }

    #[test]
    fn closed_exercise_is_denied() {
        let course = course_with_sum("gate-closed");
        assert_matches!(
            accessible_exercise(&course, &id("sum"), &Schedule::default(), UNIX_EPOCH),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn exercise_needs_its_activity() {
        let course = course_with_sum("gate-no-activity");
        fs::remove_file(course.join("releases/abc123/activities/sum.toml")).unwrap();
        assert_matches!(
            accessible_exercise(&course, &id("sum"), &open(), UNIX_EPOCH),
            Err(error) if error.kind() == io::ErrorKind::NotFound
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
