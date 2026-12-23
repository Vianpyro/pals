//! An email address as the platform compares it, lowercased as a whole (ADR-0057)

use std::{error::Error, fmt, str::FromStr};

use serde::Serialize;

// RFC 5321, section 4.5.3.1.3, less the angle brackets
const MAX: usize = 254;

// shortcut: ASCII addresses only, SMTPUTF8 ones are refused; accept them once Rust and PostgreSQL lowercase them alike
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Email(String);

impl Email {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Email {
    type Err = InvalidEmail;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let visible = value.len() <= MAX && value.bytes().all(|b| b.is_ascii_graphic());
        let parts = value.split_once('@');
        let shaped = parts.is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        });
        (visible && shaped).ok_or(InvalidEmail)?;
        Ok(Self(value.to_ascii_lowercase()))
    }
}

// Never quotes the value, because it names a person and errors reach the logs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidEmail;

impl fmt::Display for InvalidEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid email: expected local@domain in visible ASCII")
    }
}

impl Error for InvalidEmail {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_is_lowercased_whole() {
        let email: Email = "C.Dion@PALS.ca".parse().unwrap();
        assert_eq!(email.as_str(), "c.dion@pals.ca");
    }

    #[test]
    fn misshapen_email_is_invalid() {
        let long = format!("{}@pals.ca", "a".repeat(247));
        for value in [
            "",
            "pals.ca",
            "@pals.ca",
            "c.dion@",
            "a@b@c",
            "c dion@pals.ca",
            "é@pals.ca",
            &long,
        ] {
            assert_eq!(value.parse::<Email>(), Err(InvalidEmail), "{value:?}");
        }
    }

    #[test]
    fn refusal_says_what_is_expected() {
        let error = "not an address".parse::<Email>().unwrap_err();
        assert!(error.to_string().contains("local@domain"), "{error}");
    }
}
