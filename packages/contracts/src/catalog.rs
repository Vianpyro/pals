//! A space's catalog lists every published activity with its window, open or not (ADR-0020, ADR-0044)

use serde::Serialize;
use time::OffsetDateTime;
use ts_rs::TS;

use crate::{Access, Id};

#[derive(Serialize, TS)]
#[ts(export)]
pub struct CatalogEntry {
    pub id: Id,
    pub title: String,
    pub open: bool,
    /// What the student may do in it now, which after its close is what the activity allows
    pub access: Option<Access>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[ts(type = "string | null")]
    pub opens_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[ts(type = "string | null")]
    pub closes_at: Option<OffsetDateTime>,
}

/// An exercise the student drew in an open activity
#[derive(Serialize, TS)]
#[ts(export)]
pub struct ExerciseEntry {
    pub id: Id,
    pub title: String,
}
