//! The text shown for an exercise or a case, chosen by its author (ADR-0048)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Title(String);

impl TryFrom<String> for Title {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let one_line =
            !text.is_empty() && text.trim() == text && !text.chars().any(char::is_control);
        one_line.ok_or("expected one line of text without leading or trailing spaces")?;
        Ok(Self(text))
    }
}

impl From<Title> for String {
    fn from(title: Title) -> Self {
        title.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(text: &str) -> Result<Title, &'static str> {
        Title::try_from(text.to_owned())
    }

    #[test]
    fn one_line_title_accepted() {
        assert!(title("Trace of a square matrix").is_ok());
        assert!(title("n = 100 000").is_ok());
    }

    #[test]
    fn blank_title_refused() {
        title("").unwrap_err();
        title("   ").unwrap_err();
    }

    #[test]
    fn padded_title_refused() {
        title(" Sum").unwrap_err();
        title("Sum ").unwrap_err();
    }

    #[test]
    fn control_character_refused() {
        title("Sum\nof two").unwrap_err();
        title("Sum\tof two").unwrap_err();
    }

    #[test]
    fn title_gives_back_its_text() {
        assert_eq!(String::from(title("Sum").unwrap()), "Sum");
    }
}
