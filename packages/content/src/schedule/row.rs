//! One row of `schedule_windows`, named by how far it reaches (ADR-0044).

use std::{error::Error, fmt};

use super::{GroupWindow, Window};

#[derive(Debug, Clone)]
pub enum ScheduleRow {
    Extension(Window),
    Subgroup(GroupWindow),
    Group(GroupWindow),
    Space(Window),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidScheduleRow;

impl fmt::Display for InvalidScheduleRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid schedule row: only a group or a subgroup names a group")
    }
}

impl Error for InvalidScheduleRow {}

impl ScheduleRow {
    pub fn from_columns(
        scope: &str,
        group: Option<&str>,
        window: Window,
    ) -> Result<Self, InvalidScheduleRow> {
        let group_window = |id: &str| {
            id.parse()
                .map(|id| GroupWindow { id, window })
                .map_err(|_| InvalidScheduleRow)
        };
        match (scope, group) {
            ("extension", None) => Ok(Self::Extension(window)),
            ("subgroup", Some(id)) => group_window(id).map(Self::Subgroup),
            ("group", Some(id)) => group_window(id).map(Self::Group),
            ("space", None) => Ok(Self::Space(window)),
            _ => Err(InvalidScheduleRow),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::fixtures::between;
    use std::assert_matches;

    fn row(scope: &str, group: Option<&str>) -> Result<ScheduleRow, InvalidScheduleRow> {
        ScheduleRow::from_columns(scope, group, between(0, 10))
    }

    #[test]
    fn scopes_read_their_row() {
        assert_matches!(row("extension", None), Ok(ScheduleRow::Extension(_)));
        assert_matches!(row("subgroup", Some("g01-a")), Ok(ScheduleRow::Subgroup(group)) if group.id.as_str() == "g01-a");
        assert_matches!(row("group", Some("g01")), Ok(ScheduleRow::Group(group)) if group.id.as_str() == "g01");
        assert_matches!(row("space", None), Ok(ScheduleRow::Space(_)));
    }

    #[test]
    fn group_scope_needs_group() {
        assert_matches!(row("subgroup", None), Err(InvalidScheduleRow));
        assert_matches!(row("group", None), Err(InvalidScheduleRow));
    }

    #[test]
    fn extension_refuses_group() {
        assert_matches!(row("extension", Some("g01")), Err(InvalidScheduleRow));
        assert_matches!(row("space", Some("g01")), Err(InvalidScheduleRow));
    }

    #[test]
    fn unknown_scope_refused() {
        assert_matches!(row("team", None), Err(InvalidScheduleRow));
    }

    #[test]
    fn invalid_group_refused() {
        assert_matches!(row("group", Some("G 01")), Err(InvalidScheduleRow));
    }

    #[test]
    fn refusal_says_what_is_expected() {
        let error = row("space", Some("g01")).unwrap_err().to_string();
        assert!(error.contains("only a group or a subgroup"), "{error}");
    }
}
