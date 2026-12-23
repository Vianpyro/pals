//! Name a host gives an identity provider, shown in rosters and exports, and the label its sign-in
//! button shows (ADR-0057)

use std::{error::Error, fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, de};
use ts_rs::TS;

use crate::id::is_valid;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, TS)]
#[ts(export)]
pub struct ProviderSlug(String);

impl ProviderSlug {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProviderSlug {
    type Error = InvalidProviderSlug;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_valid(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidProviderSlug(value))
        }
    }
}

// By hand as for `Id`, because ts-rs cannot read `#[serde(try_from = "String")]`
impl<'de> Deserialize<'de> for ProviderSlug {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .try_into()
            .map_err(de::Error::custom)
    }
}

impl FromStr for ProviderSlug {
    type Err = InvalidProviderSlug;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidProviderSlug(String);

impl fmt::Display for InvalidProviderSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid provider {:?}: expected [a-z0-9-]+", self.0)
    }
}

impl Error for InvalidProviderSlug {}

/// As the host wrote it, never translated, such as "ÉTS" or "VHome"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ProviderLabel(String);

impl ProviderLabel {
    pub const MAX_CHARS: usize = 64;

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProviderLabel {
    type Error = InvalidProviderLabel;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let fits = !value.is_empty()
            && value.trim() == value
            && value.chars().count() <= Self::MAX_CHARS
            && !value.chars().any(char::is_control);
        if fits {
            Ok(Self(value))
        } else {
            Err(InvalidProviderLabel(value))
        }
    }
}

impl<'de> Deserialize<'de> for ProviderLabel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .try_into()
            .map_err(de::Error::custom)
    }
}

impl FromStr for ProviderLabel {
    type Err = InvalidProviderLabel;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidProviderLabel(String);

impl fmt::Display for InvalidProviderLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid provider label {:?}: expected 1 to {} characters, no control character, no space at either end",
            self.0,
            ProviderLabel::MAX_CHARS
        )
    }
}

impl Error for InvalidProviderLabel {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accented_label_is_kept() {
        assert_eq!("ÉTS".parse::<ProviderLabel>().unwrap().as_str(), "ÉTS");
    }

    #[test]
    fn blank_label_is_refused() {
        assert!("".parse::<ProviderLabel>().is_err());
        assert!(" ".parse::<ProviderLabel>().is_err());
    }

    #[test]
    fn padded_label_is_refused() {
        assert!(" VHome".parse::<ProviderLabel>().is_err());
    }

    #[test]
    fn label_holds_64_chars() {
        assert!("é".repeat(64).parse::<ProviderLabel>().is_ok());
        assert!("é".repeat(65).parse::<ProviderLabel>().is_err());
    }

    #[test]
    fn newline_label_is_refused() {
        assert!("VH\nome".parse::<ProviderLabel>().is_err());
    }

    #[test]
    fn slug_is_kept() {
        assert_eq!("ets".parse::<ProviderSlug>().unwrap().as_str(), "ets");
    }

    #[test]
    fn uppercase_is_refused() {
        assert!("ETS".parse::<ProviderSlug>().is_err());
    }

    #[test]
    fn empty_is_refused() {
        assert!("".parse::<ProviderSlug>().is_err());
    }

    #[test]
    fn slash_is_refused() {
        assert!("a/b".parse::<ProviderSlug>().is_err());
    }

    #[test]
    fn json_is_validated() {
        let slug: ProviderSlug = serde_json::from_str(r#""vhome""#).unwrap();
        assert_eq!(slug.as_str(), "vhome");
        let error = serde_json::from_str::<ProviderSlug>(r#""ETS""#).unwrap_err();
        assert!(error.to_string().contains("invalid provider"), "{error}");
    }

    #[test]
    fn label_refusal_quotes_value() {
        let error = " padded".parse::<ProviderLabel>().unwrap_err();
        assert!(error.to_string().contains("\" padded\""), "{error}");
    }
}
