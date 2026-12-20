//! What a student may do with an activity now: read it, or also run and save (ADR-0020, ADR-0044)

use serde::Serialize;
use ts_rs::TS;

/// Write includes read, so a granted access is compared with `>=`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Access {
    Read,
    Write,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn named_in_lowercase() {
        assert_eq!(
            serde_json::to_value([Access::Read, Access::Write]).unwrap(),
            json!(["read", "write"])
        );
    }

    #[test]
    fn write_includes_read() {
        assert!(Access::Write > Access::Read);
    }
}
