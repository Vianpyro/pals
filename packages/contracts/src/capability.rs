//! What a member may do in a space. The catalog is closed and changes only with the platform (ADR-0049)

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Capability {
    Run,
    ViewResults,
    ViewPrivateContent,
    ViewAccommodations,
    ManageAccommodations,
    ManageSchedules,
    ManageSources,
    ManageMembers,
    ManageRoles,
    Rejudge,
    AllGroups,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn named_as_in_sql() {
        assert_eq!(
            serde_json::to_value([
                Capability::Run,
                Capability::ViewResults,
                Capability::AllGroups
            ])
            .unwrap(),
            json!(["run", "view_results", "all_groups"])
        );
    }
}
