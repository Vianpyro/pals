//! The API's side of the single gate: an exercise is read of submitted only while open (ADR-0020)

use std::{
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use axum::http::StatusCode;
use content::activity_exercise;
use contracts::{AccountId, Id};
use serde::Deserialize;
use sqlx::PgPool;

use super::{roles, schedule, session::Session, spaces::Capability};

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
    // Safe in a path: the identifier domain allows only [a-z0-9-] (ADR-0023)
    course
        .map(|course| courses.join(course))
        .ok_or(StatusCode::FORBIDDEN)
}

/// An exercise as a student reaches it: through an activity of a space (ADR-0044)
#[derive(Deserialize)]
pub(super) struct ExerciseKey {
    pub(super) space: Id,
    pub(super) activity: Id,
    pub(super) exercise: Id,
}

pub(super) async fn open_exercise(
    pool: &PgPool,
    courses: &Path,
    session: &Session,
    key: &ExerciseKey,
) -> Result<PathBuf, StatusCode> {
    let course_dir =
        course_dir(pool, courses, &key.space, session.account, Capability::Run).await?;

    let schedule = schedule::read(pool, session, &key.space, &key.activity)
        .await
        .map_err(|error| {
            eprintln!("api: schedule: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    // Without a row the activity is closed: the same answer as an exercise outside the draw
    let seat = schedule
        .seat(&key.space, &key.activity, session.account)
        .ok_or(StatusCode::FORBIDDEN)?;

    activity_exercise(
        &course_dir,
        &key.exercise,
        seat,
        &schedule,
        SystemTime::now(),
    )
    .map_err(status_of)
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
