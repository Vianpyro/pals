//! Sign-in by an LDAP bind against the institution's directory over LDAPS only (ADR-0017)

use std::{
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use contracts::{LdapSubject, ProviderLabel, ProviderSlug, SignInProvider, Subject};
use ldap3::{
    Ldap, LdapConnAsync, LdapConnSettings, LdapError, ResultEntry, Scope, SearchEntry, ldap_escape,
};
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, pem::PemObject},
};
use serde::Deserialize;
use tokio::time;

use super::{
    accounts::{AccountPolicy, Admission, EmailTrust, IdentityKey, Profile, VerifiedIdentity},
    budget::Budget,
    providers::{ConfigError, read_secret},
};

// For the whole sign-in: a directory that does not answer refuses it instead of holding the request
const TIMEOUT: Duration = Duration::from_secs(5);
// Bind result codes (RFC 4511, appendix A)
const SUCCESS: u32 = 0;
const INVALID_CREDENTIALS: u32 = 49;
const NAME: &str = "displayName";
const EMAIL: &str = "mail";

/// The [ldap] table of identity.toml
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LdapConfig {
    slug: ProviderSlug,
    label: ProviderLabel,
    url: String,
    ca_file: PathBuf,
    base_dn: String,
    user_attribute: String,
    bind_dn: String,
    bind_password_file: PathBuf,
    // Below the failures that make the directory lock an account, within the same window
    lockout_budget: NonZeroU32,
    lockout_window_minutes: NonZeroU32,
    accounts: AccountPolicy,
}

// No Debug: it holds the service account's password
pub(super) struct Directory {
    slug: ProviderSlug,
    label: ProviderLabel,
    url: String,
    // Trusts the directory's own CA only, never the system's (ADR-0017)
    tls: Arc<ClientConfig>,
    base_dn: String,
    user_attribute: String,
    bind_dn: String,
    bind_password: String,
    budget: Budget,
    accounts: AccountPolicy,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum SignInError {
    Refused,
    Unavailable,
}

// The error is dropped: its text can carry the user's DN, which logs must not (Logs)
impl From<LdapError> for SignInError {
    fn from(_: LdapError) -> Self {
        Self::Unavailable
    }
}

impl Directory {
    pub(super) fn new(config: LdapConfig) -> Result<Self, ConfigError> {
        Ok(Self {
            url: ldaps(config.url)?,
            tls: pinned(&config.ca_file)?,
            bind_password: read_secret(&config.bind_password_file)?,
            slug: config.slug,
            label: config.label,
            base_dn: config.base_dn,
            user_attribute: config.user_attribute,
            bind_dn: config.bind_dn,
            budget: Budget::new(config.lockout_budget, config.lockout_window_minutes),
            accounts: config.accounts,
        })
    }

    pub(super) fn budget(&self) -> Budget {
        self.budget
    }

    pub(super) fn slug(&self) -> &ProviderSlug {
        &self.slug
    }

    /// A directory's mail is its data, never a proof to enroll by
    pub(super) fn admission(&self) -> Admission {
        Admission {
            accounts: self.accounts,
            emails: EmailTrust::Informative,
        }
    }

    #[cfg(test)]
    pub(super) fn enrolled(mut self) -> Self {
        self.accounts = AccountPolicy::Enrolled;
        self
    }

    /// How the sign-in page offers it
    pub(super) fn offered(&self) -> SignInProvider {
        SignInProvider {
            slug: self.slug.clone(),
            label: self.label.clone(),
        }
    }

    /// What the slug designates: this directory's tree, in the RFC 4516 form
    pub(super) fn anchor(&self) -> String {
        format!("{}/{}", self.url, self.base_dn)
    }

    #[cfg(test)]
    pub(super) fn unreachable() -> Directory {
        let tls = ClientConfig::builder()
            .with_root_certificates(RootCertStore::empty())
            .with_no_client_auth();
        Directory {
            slug: "dev".parse().unwrap(),
            label: "Dev".parse().unwrap(),
            url: "ldaps://127.0.0.1:1".to_string(),
            tls: Arc::new(tls),
            base_dn: String::new(),
            user_attribute: "uid".to_string(),
            bind_dn: String::new(),
            bind_password: String::new(),
            budget: Budget::new(NonZeroU32::MIN, NonZeroU32::MIN),
            accounts: AccountPolicy::Open,
        }
    }

    pub(super) async fn sign_in(
        &self,
        id: &LdapSubject,
        password: &str,
    ) -> Result<VerifiedIdentity, SignInError> {
        // An empty password makes an anonymous bind, which succeeds (RFC 4513, section 5.1.2)
        if password.is_empty() {
            return Err(SignInError::Refused);
        }

        time::timeout(TIMEOUT, self.authenticate(id, password))
            .await
            .unwrap_or(Err(SignInError::Unavailable))
    }

    async fn authenticate(
        &self,
        id: &LdapSubject,
        password: &str,
    ) -> Result<VerifiedIdentity, SignInError> {
        let settings = LdapConnSettings::new().set_config(Arc::clone(&self.tls));
        let (connection, mut ldap) = LdapConnAsync::with_settings(settings, &self.url).await?;
        ldap3::drive!(connection);
        ldap.simple_bind(&self.bind_dn, &self.bind_password)
            .await?
            .success()?;

        let mut account = self.find(&mut ldap, id).await?;
        password_verdict(ldap.simple_bind(&account.dn, password).await?.rc)?;

        // The directory's identifier, never the one typed
        let subject = take_first(&mut account, &self.user_attribute)
            .and_then(|id| id.parse().ok())
            .ok_or(SignInError::Unavailable)?;
        Ok(VerifiedIdentity {
            key: IdentityKey {
                provider: self.slug.clone(),
                subject: Subject::Ldap(subject),
            },
            // The directory's data, trusted as it is; an address the platform cannot compare is left out
            profile: Profile {
                name: take_first(&mut account, NAME),
                email: take_first(&mut account, EMAIL).and_then(|email| email.parse().ok()),
            },
        })
    }

    async fn find(&self, ldap: &mut Ldap, id: &LdapSubject) -> Result<SearchEntry, SignInError> {
        let filter = format!("({}={})", self.user_attribute, ldap_escape(id.as_str()));
        let attributes = [self.user_attribute.as_str(), NAME, EMAIL];
        let (entries, _) = ldap
            .search(&self.base_dn, Scope::Subtree, &filter, attributes)
            .await?
            .success()?;
        // No account or several: refused like a wrong password
        let [entry]: [ResultEntry; 1] = entries.try_into().map_err(|_| SignInError::Refused)?;
        Ok(SearchEntry::construct(entry))
    }
}

// A password must never cross the network in clear (ADR-0017)
fn ldaps(url: String) -> Result<String, ConfigError> {
    let Some(authority) = url.strip_prefix("ldaps://") else {
        return Err(ConfigError::NotLdaps(url));
    };
    // The anchor a provider is pinned to appends the base DN: a path would make two spellings of one directory
    if authority.contains('/') {
        return Err(ConfigError::UrlPath(url));
    }
    Ok(url)
}

fn pinned(ca_file: &Path) -> Result<Arc<ClientConfig>, ConfigError> {
    let refused = |error: String| ConfigError::Certificate {
        path: ca_file.to_owned(),
        error,
    };
    let mut roots = RootCertStore::empty();
    let certificates =
        CertificateDer::pem_file_iter(ca_file).map_err(|error| refused(error.to_string()))?;
    for certificate in certificates {
        let certificate = certificate.map_err(|error| refused(error.to_string()))?;
        roots
            .add(certificate)
            .map_err(|error| refused(error.to_string()))?;
    }
    if roots.is_empty() {
        return Err(refused("no certificate".to_string()));
    }

    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();

    Ok(Arc::new(config))
}

fn password_verdict(rc: u32) -> Result<(), SignInError> {
    match rc {
        SUCCESS => Ok(()),
        INVALID_CREDENTIALS => Err(SignInError::Refused),
        _ => Err(SignInError::Unavailable),
    }
}

// LDAP attributes are multi-valued: the first value is kept
fn take_first(entry: &mut SearchEntry, attribute: &str) -> Option<String> {
    entry.attrs.remove(attribute)?.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn id(value: &str) -> LdapSubject {
        value.parse().unwrap()
    }

    const PASSWORD: &str = "pals-dev";

    fn local() -> Directory {
        fixtures::directory()
    }

    // A CA that signed nothing the tests reach
    fn unrelated_ca() -> String {
        format!("{}/fixtures/unrelated-ca.pem", env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn right_password_passes() {
        assert_eq!(password_verdict(SUCCESS), Ok(()));
    }

    #[test]
    fn credentials_code_is_refused() {
        assert_eq!(
            password_verdict(INVALID_CREDENTIALS),
            Err(SignInError::Refused)
        );
    }

    #[test]
    fn other_bind_failure_is_unavailable() {
        let unwilling_to_perform = 53;
        assert_eq!(
            password_verdict(unwilling_to_perform),
            Err(SignInError::Unavailable)
        );
    }

    #[test]
    fn ldaps_url_is_kept() {
        let url = "ldaps://ldap:6360".to_string();
        assert_eq!(ldaps(url.clone()).unwrap(), url);
    }

    #[test]
    fn ca_file_is_read() {
        assert!(pinned(Path::new(&unrelated_ca())).is_ok());
    }

    #[test]
    fn file_without_ca_is_refused() {
        let manifest = format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
        assert!(pinned(Path::new(&manifest)).is_err());
    }

    #[test]
    fn missing_ca_file_is_refused() {
        assert!(pinned(Path::new("/nonexistent/ca.pem")).is_err());
    }

    #[tokio::test]
    async fn empty_password_never_binds() {
        assert_eq!(
            Directory::unreachable().sign_in(&id("etudiant1"), "").await,
            Err(SignInError::Refused)
        );
    }

    #[tokio::test]
    async fn unreachable_directory_is_unavailable() {
        assert_eq!(
            Directory::unreachable()
                .sign_in(&id("etudiant1"), PASSWORD)
                .await,
            Err(SignInError::Unavailable)
        );
    }

    #[tokio::test]
    #[ignore = "needs LDAP"]
    async fn right_password_gives_the_identity() {
        assert_eq!(
            local().sign_in(&id("etudiant1"), PASSWORD).await,
            Ok(VerifiedIdentity {
                key: fixtures::key("etudiant1"),
                profile: Profile {
                    name: Some("Céline Dion".to_string()),
                    email: Some("etudiant1@pals.ca".parse().unwrap()),
                },
            })
        );
    }

    #[tokio::test]
    #[ignore = "needs LDAP"]
    async fn typed_case_is_ignored() {
        let identity = local().sign_in(&id("ETUDIANT1"), PASSWORD).await.unwrap();
        assert_eq!(identity.key, fixtures::key("etudiant1"));
    }

    #[tokio::test]
    #[ignore = "needs LDAP"]
    async fn wrong_password_is_refused() {
        assert_eq!(
            local().sign_in(&id("etudiant1"), "wrong").await,
            Err(SignInError::Refused)
        );
    }

    #[tokio::test]
    #[ignore = "needs LDAP"]
    async fn unknown_account_is_refused() {
        assert_eq!(
            local().sign_in(&id("inconnu"), PASSWORD).await,
            Err(SignInError::Refused)
        );
    }

    #[tokio::test]
    #[ignore = "needs LDAP"]
    async fn wildcard_matches_no_account() {
        assert_eq!(
            local().sign_in(&id("etudiant1*"), PASSWORD).await,
            Err(SignInError::Refused)
        );
    }

    #[tokio::test]
    #[ignore = "needs LDAP"]
    async fn other_ca_is_unavailable() {
        let directory = Directory {
            tls: pinned(Path::new(&unrelated_ca())).unwrap(),
            ..local()
        };
        assert_eq!(
            directory.sign_in(&id("etudiant1"), PASSWORD).await,
            Err(SignInError::Unavailable)
        );
    }
}
