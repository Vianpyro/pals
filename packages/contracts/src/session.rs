//! Signing in: what the student types, and who the provider says they are (ADR-0057)

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Email, ProviderSlug, Subject};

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
    pub provider: ProviderSlug,
    #[ts(as = "String")]
    pub subject: Subject,
    pub name: Option<String>,
    #[ts(as = "Option<String>")]
    pub email: Option<Email>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identity_sends_plain_subject() {
        let identity = Identity {
            provider: "ets".parse().unwrap(),
            subject: Subject::Ldap("etudiant1".parse().unwrap()),
            name: None,
            email: Some("Etudiant1@pals.ca".parse().unwrap()),
        };
        assert_eq!(
            serde_json::to_value(identity).unwrap(),
            json!({"provider": "ets", "subject": "etudiant1", "name": null, "email": "etudiant1@pals.ca"})
        );
    }
}
