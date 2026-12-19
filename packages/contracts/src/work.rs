//! What a student writes for an item, code in one language pack or a choice (ADR-0015, ADR-0041)

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Files, Id};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export)]
pub enum Work {
    Code {
        language_pack: Id,
        files: Files,
    },
    /// Indices of the choices picked, checked against the key by the judge
    Choice {
        selected: Vec<usize>,
    },
}

impl Work {
    /// Nothing to judge, because no file holds code or no choice is picked
    pub fn is_blank(&self) -> bool {
        match self {
            Self::Code { files, .. } => files.is_blank(),
            Self::Choice { selected } => selected.is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn work(value: serde_json::Value) -> serde_json::Result<Work> {
        serde_json::from_value(value)
    }

    #[test]
    fn code_names_its_pack() {
        let code = work(json!({
            "type": "code",
            "language_pack": "python",
            "files": [{"path": "main.py", "source": "print(0)"}],
        }))
        .unwrap();
        let Work::Code {
            language_pack,
            files,
        } = code
        else {
            panic!("{code:?} is not code");
        };
        assert_eq!(language_pack.as_str(), "python");
        assert!(!files.is_blank());
    }

    #[test]
    fn choice_lists_its_picks() {
        let choice = work(json!({"type": "choice", "selected": [0, 2]})).unwrap();
        assert_eq!(
            choice,
            Work::Choice {
                selected: vec![0, 2]
            }
        );
    }

    #[test]
    fn work_is_code_or_choice() {
        assert!(work(json!({"type": "essay", "text": "x"})).is_err());
        assert!(work(json!({"type": "code", "language_pack": "python", "source": "x"})).is_err());
        assert!(work(json!({"selected": [0]})).is_err());
    }

    #[test]
    fn code_files_are_checked() {
        let clash = json!({
            "type": "code",
            "language_pack": "python",
            "files": [{"path": "a.py", "source": ""}, {"path": "A.py", "source": ""}],
        });
        assert!(work(clash).is_err());
    }

    #[test]
    fn blank_code_has_no_source() {
        let blank = work(json!({
            "type": "code",
            "language_pack": "python",
            "files": [{"path": "main.py", "source": ""}],
        }));
        assert!(blank.unwrap().is_blank());
    }

    #[test]
    fn blank_choice_has_no_pick() {
        let none = work(json!({"type": "choice", "selected": []})).unwrap();
        let one = work(json!({"type": "choice", "selected": [0]})).unwrap();
        assert!(none.is_blank());
        assert!(!one.is_blank());
    }

    #[test]
    fn work_round_trips() {
        for value in [
            json!({"type": "code", "language_pack": "c", "files": [{"path": "a/b.c", "source": "int x;"}]}),
            json!({"type": "choice", "selected": []}),
        ] {
            let parsed = work(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
        }
    }
}
