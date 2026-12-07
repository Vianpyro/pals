//! Signing in: what the student types, and who the directory says they are (ADR-0017)

use std::{error::Error, fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A person's identifier in the institution's directorym which isgnores case: one spelling per person
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct DirectoryId(String);

impl DirectoryId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for DirectoryId {
    type Err = InvalidDirectoryId;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let visible = !value.is_empty() && value.bytes().all(|b| b.is_ascii_graphic());
        visible.ok_or(InvalidDirectoryId)?;
        Ok(Self(value.to_ascii_lowercase()))
    }
}

// Never quotes the value: it names a person, and errors reach the logs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDirectoryId;

impl fmt::Display for InvalidDirectoryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid directory identifier: expected visible ASCII characters")
    }
}

impl Error for InvalidDirectoryId {}

// No Debug: it holds the password
#[derive(Deserialize, TS)]
#[ts(export)]
pub struct Credentials {
    pub id: String,
    pub password: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Identity {
    #[ts(as = "String")]
    pub id: DirectoryId,
    pub name: Option<String>,
    pub email: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id(value: &str) -> DirectoryId {
        value.parse().unwrap()
    }

    #[test]
    fn directory_id_ignores_case() {
        assert_eq!(id("ETUDIANT1"), id("etudiant1"));
        assert_eq!(id("Etudiant1").as_str(), "etudiant1");
    }

    #[test]
    fn directory_id_keeps_punctuation() {
        assert_eq!(id("c.dion@log791.ca").as_str(), "c.dion@log791.ca");
    }

    #[test]
    fn unprintable_id_is_invalid() {
        for value in [
            "",
            " etudiant1",
            "etudiant 1",
            "etudiant1\n",
            "\0",
            "étudiant1",
        ] {
            assert_eq!(
                value.parse::<DirectoryId>(),
                Err(InvalidDirectoryId),
                "{value:?}"
            );
        }
    }

    #[test]
    fn identity_sends_plain_id() {
        let identity = Identity {
            id: id("etudiant1"),
            name: None,
            email: None,
        };
        assert_eq!(
            serde_json::to_value(identity).unwrap(),
            json!({"id": "etudiant1", "name": null, "email": null})
        );
    }
}
