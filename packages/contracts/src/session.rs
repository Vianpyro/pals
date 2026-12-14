//! Signing in: the ways the page offers, what the student types, and who the provider says they are
//! (ADR-0057)

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Email, ProviderLabel, ProviderSlug, Subject};

/// The directory's form if there is one, then one button per OpenID provider. At most one
/// directory, as `identity.toml` allows.
#[derive(Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SignInOptions {
    pub directory: Option<SignInProvider>,
    pub openid: Vec<SignInProvider>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SignInProvider {
    pub slug: ProviderSlug,
    pub label: ProviderLabel,
}

/// Why an OpenID sign-in came back to the page with no session, in `?sign-in=`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SignInFailure {
    /// The provider, or the student at its page, said no
    Refused,
    /// Too slow, already used, or started in another browser
    Expired,
    /// The provider could not be reached, or answered nonsense
    Unavailable,
    /// The provider vouched for the person, but no roster names them and the host opens no account
    NotEnrolled,
}

impl SignInFailure {
    /// As serialized, for the query string
    pub const fn code(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Expired => "expired",
            Self::Unavailable => "unavailable",
            Self::NotEnrolled => "not-enrolled",
        }
    }
}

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

    #[test]
    fn failure_code_is_its_json() {
        for failure in [
            SignInFailure::Refused,
            SignInFailure::Expired,
            SignInFailure::Unavailable,
        ] {
            assert_eq!(
                serde_json::to_value(failure).unwrap(),
                json!(failure.code())
            );
        }
    }

    #[test]
    fn options_send_slug_and_label() {
        let vhome = SignInProvider {
            slug: "vhome".parse().unwrap(),
            label: "VHome".parse().unwrap(),
        };
        let options = SignInOptions {
            directory: None,
            openid: vec![vhome],
        };
        assert_eq!(
            serde_json::to_value(options).unwrap(),
            json!({"directory": null, "openid": [{"slug": "vhome", "label": "VHome"}]})
        );
    }
}
