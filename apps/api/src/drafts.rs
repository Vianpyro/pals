//! A student's draft of an exercise. The server's copy is the truth (ADR-0038)

use std::{path, sync::Arc};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use contracts::{AccountId, Draft, DraftSaved, DraftWrite, Id, Work};
use sqlx::{PgPool, types::Json as Jsonb};

use super::{gate, session::Session};

fn internal_error(error: impl std::fmt::Display) -> StatusCode {
    eprintln!("api: draft: {error}");
    StatusCode::INTERNAL_SERVER_ERROR
}

fn revision(stored: i64) -> Result<u32, StatusCode> {
    u32::try_from(stored).map_err(internal_error)
}

fn replayed(write: &DraftWrite, current: &Draft) -> bool {
    write.base.checked_add(1) == Some(current.revision)
        && current.work.as_ref() == Some(&write.work)
}

async fn current(
    pool: &PgPool,
    author: AccountId,
    space: &Id,
    activity: &Id,
    exercise: &Id,
) -> Result<Draft, StatusCode> {
    let Some(row) = sqlx::query!(
        r#"
            SELECT revision, work AS "work: Jsonb<Work>"
            FROM drafts WHERE author = $1 AND space = $2::text AND activity = $3::text AND exercise = $4::text
        "#,
        author.uuid(),
        space.as_str(),
        activity.as_str(),
        exercise.as_str(),
    )
    .fetch_optional(pool)
    .await
    .map_err(internal_error)?
    else {
        return Ok(Draft::default());
    };

    Ok(Draft {
        revision: revision(row.revision)?,
        work: Some(row.work.0),
    })
}

async fn apply(
    pool: &PgPool,
    author: AccountId,
    space: &Id,
    activity: &Id,
    exercise: &Id,
    write: &DraftWrite,
) -> Result<Option<u32>, StatusCode> {
    sqlx::query_scalar!(
        r#"
            INSERT INTO drafts (author, space, activity, exercise, revision, work)
            VALUES ($1, $2::text, $3::text, $4::text, $5::bigint + 1, $6)
            ON CONFLICT (author, space, activity, exercise) DO UPDATE
                SET revision = excluded.revision, work = excluded.work, saved_at = now()
                WHERE drafts.revision = $5::bigint
            RETURNING revision
        "#,
        author.uuid(),
        space.as_str(),
        activity.as_str(),
        exercise.as_str(),
        i64::from(write.base),
        Jsonb(&write.work) as _,
    )
    .fetch_optional(pool)
    .await
    .map_err(internal_error)?
    .map(revision)
    .transpose()
}

// These routes serve plain exercises: each one is its own activity (ADR-0043)
pub(super) async fn draft(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path((space, exercise)): Path<(Id, Id)>,
) -> Result<Json<Draft>, StatusCode> {
    gate::open_exercise(&pool, &courses, &session, &space, &exercise).await?;
    let author = session.account;
    current(&pool, author, &space, &exercise, &exercise)
        .await
        .map(Json)
}

pub(super) async fn save(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path((space, exercise)): Path<(Id, Id)>,
    Json(write): Json<DraftWrite>,
) -> Result<Response, StatusCode> {
    gate::open_exercise(&pool, &courses, &session, &space, &exercise).await?;
    let author = session.account;

    if let Some(revision) = apply(&pool, author, &space, &exercise, &exercise, &write).await? {
        return Ok(Json(DraftSaved { revision }).into_response());
    }

    let current = current(&pool, author, &space, &exercise, &exercise).await?;
    if replayed(&write, &current) {
        return Ok(Json(DraftSaved {
            revision: current.revision,
        })
        .into_response());
    }

    // Not an error: the student chooses between their version and this one (ADR-0038)
    Ok((StatusCode::CONFLICT, Json(current)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{File, Work};

    fn code(source: &str) -> Work {
        let file = File {
            path: "main.py".parse().unwrap(),
            source: source.to_string(),
        };
        Work::Code {
            language_pack: "python".parse().unwrap(),
            files: vec![file].try_into().unwrap(),
        }
    }

    fn write(base: u32, source: &str) -> DraftWrite {
        DraftWrite {
            base,
            work: code(source),
        }
    }

    fn draft(revision: u32, source: &str) -> Draft {
        Draft {
            revision,
            work: Some(code(source)),
        }
    }

    #[test]
    fn same_write_is_a_replay() {
        assert!(replayed(&write(3, "print(1)"), &draft(4, "print(1)")));
    }

    #[test]
    fn different_write_is_not_a_replay() {
        assert!(!replayed(&write(3, "print(1)"), &draft(4, "print(2)")));
        assert!(!replayed(&write(2, "print(1)"), &draft(4, "print(1)")));
    }

    #[test]
    fn last_revision_has_no_next() {
        assert!(!replayed(&write(u32::MAX, ""), &draft(0, "")));
    }
}
