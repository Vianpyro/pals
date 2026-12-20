//! The API side of the single gate: an exercise is read while its activity grants reading, and submitted while it grants writing (ADR-0020, ADR-0044)

use std::{
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use axum::http::StatusCode;
use content::{
    Access, ListedExercise, Release, Revision, Schedule, Seat, activity_exercise,
    activity_exercises,
};
use contracts::{AccountId, ExerciseEntry, Id};
use serde::Deserialize;
use sqlx::PgPool;

use super::{roles, schedule, session::Session, sittings, spaces::Capability};

pub(super) async fn course_dir(
    pool: &PgPool,
    courses: &Path,
    space: &Id,
    account: AccountId,
    capability: Capability,
) -> Result<PathBuf, StatusCode> {
    let course = roles::course(pool, space, account, capability)
        .await
        .map_err(|error| {
            eprintln!("api: roles: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    // Safe in a path because the identifier domain allows only [a-z0-9-] (ADR-0023)
    course
        .map(|course| courses.join(course))
        .ok_or(StatusCode::FORBIDDEN)
}

/// A student reaches an exercise through an activity of a space (ADR-0044)
#[derive(Deserialize)]
pub(super) struct ExerciseKey {
    pub(super) space: Id,
    pub(super) activity: Id,
    pub(super) exercise: Id,
}

#[derive(Deserialize)]
pub(super) struct ActivityKey {
    pub(super) space: Id,
    pub(super) activity: Id,
}

pub(super) async fn drawn_exercises(
    pool: &PgPool,
    courses: &Path,
    session: &Session,
    key: &ActivityKey,
) -> Result<Vec<ExerciseEntry>, StatusCode> {
    let listed = seated(
        pool,
        courses,
        session,
        &key.space,
        &key.activity,
        |release, seat, schedule| activity_exercises(release, seat, schedule, SystemTime::now()),
    )
    .await?;
    Ok(listed
        .into_iter()
        .map(|ListedExercise { id, title }| ExerciseEntry {
            id,
            title: title.into(),
        })
        .collect())
}

pub(super) struct Opened {
    pub(super) release: Revision,
    pub(super) dir: PathBuf,
}

pub(super) async fn open_exercise(
    pool: &PgPool,
    courses: &Path,
    session: &Session,
    key: &ExerciseKey,
    wanted: Access,
) -> Result<Opened, StatusCode> {
    seated(
        pool,
        courses,
        session,
        &key.space,
        &key.activity,
        |release, seat, schedule| {
            let dir = activity_exercise(
                release,
                &key.exercise,
                seat,
                schedule,
                wanted,
                SystemTime::now(),
            )?;
            Ok(Opened {
                release: release.revision().clone(),
                dir,
            })
        },
    )
    .await
}

/// Reads through the session's seat in the activity, with one release, its seat and its schedule
async fn seated<T>(
    pool: &PgPool,
    courses: &Path,
    session: &Session,
    space: &Id,
    activity: &Id,
    read: impl FnOnce(&Release, Seat, &Schedule) -> io::Result<T>,
) -> Result<T, StatusCode> {
    let course_dir = course_dir(pool, courses, space, session.account, Capability::Run).await?;

    let schedule = schedule::read(pool, session, space, activity)
        .await
        .map_err(|error| {
            eprintln!("api: schedule: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    let seat = schedule
        .seat(space, activity, session.account)
        .ok_or(StatusCode::FORBIDDEN)?;

    let release = sitting_release(pool, &course_dir, seat, &schedule).await?;
    read(&release, seat, &schedule).map_err(status_of)
}

async fn sitting_release(
    pool: &PgPool,
    course_dir: &Path,
    seat: Seat<'_>,
    schedule: &Schedule,
) -> Result<Release, StatusCode> {
    let internal = |error: sqlx::Error| {
        eprintln!("api: sitting: {error}");
        StatusCode::INTERNAL_SERVER_ERROR
    };
    if let Some(revision) = sittings::pinned(pool, seat).await.map_err(internal)? {
        return Ok(Release::at(course_dir, revision));
    }
    let active = Release::active(course_dir).map_err(status_of)?;
    let activity = content::activity(&active, seat.activity).map_err(status_of)?;
    if !activity.has_final_submission() || !schedule.is_open(&activity, SystemTime::now()) {
        return Ok(active);
    }
    let revision = sittings::pin(pool, seat, active.revision())
        .await
        .map_err(internal)?;
    Ok(Release::at(course_dir, revision))
}

pub(super) fn status_of(error: io::Error) -> StatusCode {
    match error.kind() {
        io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        io::ErrorKind::PermissionDenied => StatusCode::FORBIDDEN,
        _ => {
            eprintln!("api: exercise: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
