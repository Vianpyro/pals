//! What a person chose for the interface, kept on their account (ADR-0055)

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct Preferences {
    pub theme: ThemePreference,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn named_as_in_sql() {
        let themes = [
            ThemePreference::System,
            ThemePreference::Light,
            ThemePreference::Dark,
        ];
        assert_eq!(
            serde_json::to_value(themes).unwrap(),
            json!(["system", "light", "dark"])
        );
    }

    #[test]
    fn chosen_theme_is_read() {
        let theme: ThemePreference = serde_json::from_str(r#""dark""#).unwrap();
        assert_eq!(theme, ThemePreference::Dark);
    }

    #[test]
    fn other_theme_is_refused() {
        assert!(serde_json::from_str::<ThemePreference>(r#""blue""#).is_err());
    }

    #[test]
    fn preferences_name_theme() {
        let preferences = Preferences {
            theme: ThemePreference::Light,
        };
        assert_eq!(
            serde_json::to_value(preferences).unwrap(),
            json!({"theme": "light"})
        );
    }
}
