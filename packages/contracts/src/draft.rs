//! A student's draft of an exercise, saved revision after revision (ADR-0038)

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Work;

/// The initial revision has no work, so the student starts from the templates
#[derive(Default, Serialize, TS)]
#[ts(export)]
pub struct Draft {
    pub revision: u32,
    pub work: Option<Work>,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct DraftWrite {
    pub base: u32,
    pub work: Work,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct DraftSaved {
    pub revision: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blank_draft_has_no_work() {
        assert_eq!(
            serde_json::to_value(Draft::default()).unwrap(),
            json!({"revision": 0, "work": null})
        );
    }

    #[test]
    fn write_carries_its_work() {
        let write: DraftWrite =
            serde_json::from_value(json!({"base": 2, "work": {"type": "choice", "selected": [1]}}))
                .unwrap();
        assert_eq!(write.base, 2);
        assert_eq!(write.work, Work::Choice { selected: vec![1] });
    }

    #[test]
    fn write_needs_its_work() {
        let old = json!({"base": 0, "language_pack": "python", "source": "print(1)"});
        assert!(serde_json::from_value::<DraftWrite>(old).is_err());
    }
}
