//! Who a provider says a person is, each protocol with its own rules (ADR-0057)

use std::{error::Error, fmt, str::FromStr};

use serde::{Serialize, Serializer};

// The identities table holds any subject in 255 bytes, the most an OpenID provider may send
const MAX: usize = 255;

/// A directory's identifier. It ignores case, so each person has one spelling
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct LdapSubject(String);

impl LdapSubject {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for LdapSubject {
    type Err = InvalidSubject;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let visible =
            (1..=MAX).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic());
        visible.ok_or(InvalidSubject)?;
        Ok(Self(value.to_ascii_lowercase()))
    }
}

/// An OpenID provider's `sub` claim, kept byte for byte because case is part of it
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct OidcSubject(String);

impl OidcSubject {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for OidcSubject {
    type Err = InvalidSubject;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let ascii = (1..=MAX).contains(&value.len())
            && value.bytes().all(|b| b.is_ascii() && !b.is_ascii_control());
        ascii.ok_or(InvalidSubject)?;
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Subject {
    Ldap(LdapSubject),
    Oidc(OidcSubject),
}

impl Subject {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ldap(subject) => subject.as_str(),
            Self::Oidc(subject) => subject.as_str(),
        }
    }
}

// The protocol is the provider's, never repeated next to the value
impl Serialize for Subject {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

// Never quotes the value, because it names a person and errors reach the logs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidSubject;

impl fmt::Display for InvalidSubject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "invalid subject: expected 1 to 255 ASCII characters, visible ones for a directory",
        )
    }
}

impl Error for InvalidSubject {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ldap(value: &str) -> LdapSubject {
        value.parse().unwrap()
    }

    #[test]
    fn ldap_subject_ignores_case() {
        assert_eq!(ldap("ETUDIANT1"), ldap("etudiant1"));
        assert_eq!(ldap("Etudiant1").as_str(), "etudiant1");
    }

    #[test]
    fn ldap_subject_keeps_punctuation() {
        assert_eq!(ldap("c.dion@pals.ca").as_str(), "c.dion@pals.ca");
    }

    #[test]
    fn unprintable_ldap_subject_is_invalid() {
        let long = "a".repeat(256);
        for value in [
            "",
            " etudiant1",
            "etudiant 1",
            "etudiant1\n",
            "\0",
            "étudiant1",
            &long,
        ] {
            assert_eq!(
                value.parse::<LdapSubject>(),
                Err(InvalidSubject),
                "{value:?}"
            );
        }
    }

    #[test]
    fn oidc_subject_keeps_case() {
        let subject: OidcSubject = "AbC-123 x".parse().unwrap();
        assert_eq!(subject.as_str(), "AbC-123 x");
    }

    #[test]
    fn oidc_subject_holds_255_bytes() {
        assert!("a".repeat(255).parse::<OidcSubject>().is_ok());
        for value in ["", "é", "a\tb", &"a".repeat(256)] {
            assert_eq!(
                value.parse::<OidcSubject>(),
                Err(InvalidSubject),
                "{value:?}"
            );
        }
    }

    #[test]
    fn subject_sends_plain_value() {
        let subject = Subject::Ldap(ldap("etudiant1"));
        assert_eq!(serde_json::to_value(subject).unwrap(), "etudiant1");
    }

    #[test]
    fn refusal_says_what_is_expected() {
        let error = "".parse::<LdapSubject>().unwrap_err();
        assert!(error.to_string().contains("1 to 255"), "{error}");
    }
}
