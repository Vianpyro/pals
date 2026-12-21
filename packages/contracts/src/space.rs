//! The spaces an account belongs to, listed on its home page (ADR-0049)

use serde::Serialize;
use ts_rs::TS;

use crate::Id;

#[derive(Serialize, TS)]
#[ts(export)]
pub struct SpaceEntry {
    pub id: Id,
    pub course: Id,
    pub term: Id,
    pub title: String,
}
