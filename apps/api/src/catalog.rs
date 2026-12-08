//! A space's catalog: every published exercise with its dates, open or not (ADR-0020)

use std::{io, path, sync::Arc, time::SystemTime};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use contracts::{CatalogEntry, Id};
use sqlx::PgPool;

use super::{gate, schedule, session::Session, spaces::Capability};

pub(super) async fn catalog(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path(space): Path<Id>,
) -> Result<Json<Vec<CatalogEntry>>, StatusCode> {
    let course_dir =
        gate::course_dir(&pool, &courses, &space, session.account, Capability::Run).await?;
    let ids = content::exercises(&course_dir).map_err(gate::status_of)?;
    // One instant for the whole list: two exercises never disagree about what time it is
    let now = SystemTime::now();

    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        let schedule = schedule::read(&pool, &session, &space, &id)
            .await
            .map_err(|error| {
                eprintln!("api: catalog: {error}");
                StatusCode::INTERNAL_SERVER_ERROR
            })?;
        let window = match content::activity(&course_dir, &id) {
            Ok(activity) => schedule.window(&activity),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(gate::status_of(error)),
        };
        entries.push(CatalogEntry {
            id,
            open: window.is_some_and(|window| window.contains(now)),
            opens_at: window.map(|window| window.opens_at.into()),
            closes_at: window.and_then(|window| window.closes_at).map(Into::into),
        });
    }

    Ok(Json(entries))
}
