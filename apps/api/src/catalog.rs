//! A space's catalog: every published activity with its window, open or not (ADR-0020, ADR-0044)

use std::{path, sync::Arc, time::SystemTime};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use content::Release;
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
    let release = Release::active(&course_dir).map_err(gate::status_of)?;
    let ids = content::activities(&release).map_err(gate::status_of)?;
    // One instant for the whole list, so two activities never disagree about the time
    let now = SystemTime::now();

    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        let activity = content::activity(&release, &id).map_err(gate::status_of)?;
        let schedule = schedule::read(&pool, &session, &space, &id)
            .await
            .map_err(|error| {
                eprintln!("api: catalog: {error}");
                StatusCode::INTERNAL_SERVER_ERROR
            })?;
        let window = schedule.window(&activity);
        entries.push(CatalogEntry {
            title: activity.title().clone().into(),
            id,
            open: window.is_some_and(|window| window.contains(now)),
            access: schedule.access(&activity, now),
            opens_at: window.map(|window| window.opens_at.into()),
            closes_at: window.and_then(|window| window.closes_at).map(Into::into),
        });
    }

    Ok(Json(entries))
}
