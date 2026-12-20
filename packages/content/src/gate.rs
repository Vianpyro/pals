//! The single gate every read of an exercise goes through (ADR-0020).

use std::{io, path::PathBuf, time::SystemTime};

use contracts::{AccountId, Id};

use crate::{
    Access, Release, Schedule, Sitting, Title, activity, exercise::exercise_dir,
    release::public_manifest,
};

#[derive(Debug, Clone, Copy)]
pub struct Seat<'a> {
    pub space: &'a Id,
    pub activity: &'a Id,
    pub sitting: Sitting<'a>,
    pub student: AccountId,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ListedExercise {
    pub id: Id,
    pub title: Title,
}

pub fn activity_exercises(
    release: &Release,
    seat: Seat,
    schedule: &Schedule,
    now: SystemTime,
) -> io::Result<Vec<ListedExercise>> {
    drawn(release, seat, schedule, Access::Read, now)?
        .into_iter()
        .map(|id| {
            let dir = exercise_dir(release.dir(), &id)?;
            let title = public_manifest(&dir)?.title;
            Ok(ListedExercise { id, title })
        })
        .collect()
}

fn drawn(
    release: &Release,
    seat: Seat,
    schedule: &Schedule,
    wanted: Access,
    now: SystemTime,
) -> io::Result<Vec<Id>> {
    let activity = activity(release, seat.activity)?;
    schedule
        .access(&activity, now)
        .is_some_and(|granted| granted >= wanted)
        .ok_or_else(|| closed(seat.activity))?;
    Ok(activity.draw(seat).into_iter().cloned().collect())
}

pub fn activity_exercise(
    release: &Release,
    exercise: &Id,
    seat: Seat,
    schedule: &Schedule,
    wanted: Access,
    now: SystemTime,
) -> io::Result<PathBuf> {
    drawn(release, seat, schedule, wanted, now)?
        .contains(exercise)
        .ok_or_else(|| closed(exercise))?;
    exercise_dir(release.dir(), exercise)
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
        Access, PUBLIC_MANIFEST, Window,
        fixtures::{ACTIVITY, course_with_activity, student},
    };
    use std::{
        assert_matches, fs,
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

    fn weekly(release: &Release, exercise: &str, schedule: &Schedule) -> io::Result<PathBuf> {
        on_weekly(|seat| {
            activity_exercise(
                release,
                &id(exercise),
                seat,
                schedule,
                Access::Write,
                UNIX_EPOCH,
            )
        })
    }

    fn closed_weekly(name: &str, policy: &str) -> Release {
        let text = format!("after_close = \"{policy}\"\n{ACTIVITY}");
        Release::active(&course_with_activity(name, &text)).unwrap()
    }

    fn after_close(release: &Release, access: Access) -> io::Result<PathBuf> {
        let closed = UNIX_EPOCH + Duration::from_mins(120);
        on_weekly(|seat| activity_exercise(release, &id("a"), seat, &open(), access, closed))
    }

    #[test]
    fn open_activity_lists_draw() {
        let release = Release::active(&course_with_activity("gate-draw", ACTIVITY)).unwrap();
        let drawn = on_weekly(|seat| activity_exercises(&release, seat, &open(), UNIX_EPOCH));
        let listed = |name: &str| ListedExercise {
            id: id(name),
            title: format!("Exercise {name}").try_into().unwrap(),
        };
        assert_eq!(drawn.unwrap(), [listed("a"), listed("d"), listed("c")]);
    }

    #[test]
    fn untitled_exercise_not_listed() {
        let course = course_with_activity("gate-untitled", ACTIVITY);
        let release = Release::active(&course).unwrap();
        fs::remove_file(release.dir().join("exercises/a").join(PUBLIC_MANIFEST)).unwrap();
        assert_matches!(
            on_weekly(|seat| activity_exercises(&release, seat, &open(), UNIX_EPOCH)),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        );
    }

    #[test]
    fn closed_activity_lists_nothing() {
        let release = Release::active(&course_with_activity("gate-draw-closed", ACTIVITY)).unwrap();
        let closed = Schedule::default();
        assert_matches!(
            on_weekly(|seat| activity_exercises(&release, seat, &closed, UNIX_EPOCH)),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn drawn_exercise_resolves() {
        let course = course_with_activity("gate-drawn", ACTIVITY);
        let release = Release::active(&course).unwrap();
        assert_eq!(
            weekly(&release, "a", &open()).unwrap(),
            course.join("releases/abc123/exercises/a")
        );
    }

    #[test]
    fn release_outlives_publication() {
        let course = course_with_activity("gate-published", ACTIVITY);
        let release = Release::active(&course).unwrap();
        fs::create_dir_all(course.join("releases/def456")).unwrap();
        fs::write(course.join("current"), "def456").unwrap();
        assert_eq!(
            weekly(&release, "a", &open()).unwrap(),
            course.join("releases/abc123/exercises/a")
        );
    }

    #[test]
    fn undrawn_exercise_is_denied() {
        let release = Release::active(&course_with_activity("gate-undrawn", ACTIVITY)).unwrap();
        assert_matches!(
            weekly(&release, "b", &open()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn closed_activity_is_denied() {
        let release =
            Release::active(&course_with_activity("gate-activity-closed", ACTIVITY)).unwrap();
        assert_matches!(
            weekly(&release, "a", &Schedule::default()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn read_only_reads_after_close() {
        let release = closed_weekly("gate-read-only-read", "read-only");
        assert!(after_close(&release, Access::Read).is_ok());
    }

    #[test]
    fn read_only_refuses_writes() {
        let release = closed_weekly("gate-read-only-write", "read-only");
        assert_matches!(
            after_close(&release, Access::Write),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn hidden_refuses_reads() {
        let release = closed_weekly("gate-hidden-read", "hidden");
        assert_matches!(
            after_close(&release, Access::Read),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn open_writes_after_close() {
        let release = closed_weekly("gate-open-write", "open");
        assert!(after_close(&release, Access::Write).is_ok());
    }

    #[test]
    fn read_only_lists_after_close() {
        let release = closed_weekly("gate-read-only-list", "read-only");
        let closed = UNIX_EPOCH + Duration::from_mins(120);
        let listed = on_weekly(|seat| activity_exercises(&release, seat, &open(), closed));
        assert_eq!(listed.unwrap().len(), 3);
    }
}
