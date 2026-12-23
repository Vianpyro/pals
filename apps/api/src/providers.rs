//! The identity providers a host declares in identity.toml (ADR-0057)

use std::{
    collections::HashMap,
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
};

use contracts::{ProviderSlug, Subject};
use serde::Deserialize;
use sqlx::PgPool;

use super::{
    directory::{Directory, LdapConfig},
    oidc::{OidcConfig, OidcProvider},
    roster::Declared,
};

/// What the host declares, at least one provider
pub(super) struct Providers {
    pub(super) ldap: Option<Directory>,
    pub(super) oidc: Vec<OidcProvider>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    ldap: Option<LdapConfig>,
    #[serde(default)]
    oidc: Vec<OidcConfig>,
}

#[derive(Debug)]
pub(super) enum ConfigError {
    Read { path: PathBuf, error: io::Error },
    Syntax(toml::de::Error),
    NoProvider,
    NotLdaps(String),
    UrlPath(String),
    EmptySecret(PathBuf),
    Certificate { path: PathBuf, error: String },
    NotHttps(String),
    Redirect { url: String, expected: String },
    Http(String),
    DuplicateSlug(ProviderSlug),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Syntax(error) => write!(f, "identity.toml: {error}"),
            Self::NoProvider => write!(f, "identity.toml declares no identity provider"),
            Self::NotLdaps(url) => write!(f, "the LDAP url must start with `ldaps://`, not {url}"),
            Self::UrlPath(url) => write!(f, "the LDAP url must hold no path: {url}"),
            Self::EmptySecret(path) => write!(f, "{}: empty", path.display()),
            Self::Certificate { path, error } => write!(f, "{}: {error}", path.display()),
            Self::NotHttps(url) => write!(f, "an OpenID url must start with `https://`, not {url}"),
            Self::Redirect { url, expected } => {
                write!(
                    f,
                    "the redirect url {url} must be https and end with {expected}"
                )
            }
            Self::Http(error) => write!(f, "OpenID client: {error}"),
            Self::DuplicateSlug(slug) => write!(f, "two providers are named {}", slug.as_str()),
        }
    }
}

impl Error for ConfigError {}

impl Providers {
    pub(super) fn load(path: &Path) -> Result<Self, ConfigError> {
        Self::parse(&read(path)?)
    }

    pub(super) fn parse(text: &str) -> Result<Self, ConfigError> {
        let file: File = toml::from_str(text).map_err(ConfigError::Syntax)?;
        let ldap = file.ldap.map(Directory::new).transpose()?;
        let oidc = file
            .oidc
            .into_iter()
            .map(OidcProvider::new)
            .collect::<Result<Vec<_>, _>>()?;
        let mut slugs: Vec<&ProviderSlug> = ldap.iter().map(Directory::slug).collect();
        slugs.extend(oidc.iter().map(OidcProvider::slug));
        if slugs.is_empty() {
            return Err(ConfigError::NoProvider);
        }
        for (index, slug) in slugs.iter().enumerate() {
            if slugs[..index].contains(slug) {
                return Err(ConfigError::DuplicateSlug((*slug).clone()));
            }
        }
        Ok(Self { ldap, oidc })
    }

    /// What a roster or an operator's command needs to read a person of each provider
    pub(super) fn declared(&self) -> HashMap<ProviderSlug, Declared> {
        let directory = self.ldap.iter().map(|directory| {
            let declared = Declared {
                protocol: Protocol::Ldap,
                emails: directory.admission().emails,
            };
            (directory.slug().clone(), declared)
        });
        let oidc = self.oidc.iter().map(|provider| {
            let declared = Declared {
                protocol: Protocol::Oidc,
                emails: provider.admission().emails,
            };
            (provider.slug().clone(), declared)
        });
        directory.chain(oidc).collect()
    }
}

/// A secret file, without the newline an editor or Ansible may end it with
pub(super) fn read_secret(path: &Path) -> Result<String, ConfigError> {
    let text = read(path)?;
    let secret = text.strip_suffix('\n').unwrap_or(&text);
    if secret.is_empty() {
        return Err(ConfigError::EmptySecret(path.to_owned()));
    }
    Ok(secret.to_owned())
}

fn read(path: &Path) -> Result<String, ConfigError> {
    fs::read_to_string(path).map_err(|error| ConfigError::Read {
        path: path.to_owned(),
        error,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "identity_protocol", rename_all = "lowercase")]
pub(super) enum Protocol {
    Ldap,
    Oidc,
}

impl Protocol {
    /// A subject of this protocol. A directory ignores its case, an OpenID provider never does
    pub(super) fn subject(self, text: &str) -> Option<Subject> {
        match self {
            Self::Ldap => text.parse().ok().map(Subject::Ldap),
            Self::Oidc => text.parse().ok().map(Subject::Oidc),
        }
    }
}

impl From<&Subject> for Protocol {
    fn from(subject: &Subject) -> Self {
        match subject {
            Subject::Ldap(_) => Self::Ldap,
            Subject::Oidc(_) => Self::Oidc,
        }
    }
}

#[derive(Debug)]
pub(super) enum PinError {
    Repointed {
        slug: ProviderSlug,
        pinned: String,
        configured: String,
    },
    Renamed {
        anchor: String,
        pinned: String,
        configured: ProviderSlug,
    },
    Retired(ProviderSlug),
    Database(sqlx::Error),
}

impl fmt::Display for PinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repointed {
                slug,
                pinned,
                configured,
            } => write!(
                f,
                "{slug} names {pinned}, not {configured}; if the provider moved, run `api providers repoint {slug} {configured}`",
                slug = slug.as_str()
            ),
            Self::Renamed {
                anchor,
                pinned,
                configured,
            } => write!(
                f,
                "{anchor} is named {pinned}, not {}; renaming a provider would split its accounts",
                configured.as_str()
            ),
            Self::Retired(slug) => write!(
                f,
                "{slug} was retired when identity.toml stopped declaring it; to bring it back, run `api providers reinstate {slug}`",
                slug = slug.as_str()
            ),
            Self::Database(error) => write!(f, "pinning the identity providers: {error}"),
        }
    }
}

impl Error for PinError {}

impl From<sqlx::Error> for PinError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

#[derive(Debug)]
pub(super) enum RepointError {
    Unknown(ProviderSlug),
    Taken(String),
    Database(sqlx::Error),
}

impl fmt::Display for RepointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(slug) => write!(f, "no provider is named {}", slug.as_str()),
            Self::Taken(anchor) => write!(f, "another provider already names {anchor}"),
            Self::Database(error) => write!(f, "repointing the provider: {error}"),
        }
    }
}

impl Error for RepointError {}

#[derive(Debug)]
pub(super) enum ReinstateError {
    Unknown(ProviderSlug),
    NotRetired(ProviderSlug),
    Database(sqlx::Error),
}

impl fmt::Display for ReinstateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(slug) => write!(f, "no provider named {}", slug.as_str()),
            Self::NotRetired(slug) => write!(f, "{} is not retired", slug.as_str()),
            Self::Database(error) => write!(f, "reinstating the provider: {error}"),
        }
    }
}

impl Error for ReinstateError {}

impl From<sqlx::Error> for ReinstateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// A provider identity.toml stopped declaring, with the sessions that ended with it
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Retired {
    pub(super) slug: String,
    pub(super) sessions: i64,
}

/// Records each provider's slug the first time, then refuses any other meaning for it
pub(super) async fn pin(pool: &PgPool, providers: &Providers) -> Result<Vec<Retired>, PinError> {
    let mut declared = Vec::new();
    if let Some(directory) = &providers.ldap {
        pin_one(pool, directory.slug(), Protocol::Ldap, &directory.anchor()).await?;
        declared.push(directory.slug().as_str());
    }
    for provider in &providers.oidc {
        pin_one(pool, provider.slug(), Protocol::Oidc, &provider.anchor()).await?;
        declared.push(provider.slug().as_str());
    }
    Ok(retire(pool, &declared).await?)
}

// One statement, so a provider is never retired with its sessions left behind
async fn retire(pool: &PgPool, declared: &[&str]) -> sqlx::Result<Vec<Retired>> {
    sqlx::query_as!(
        Retired,
        r#"
            WITH retired AS (
                UPDATE identity_providers SET retired_at = now()
                WHERE retired_at IS NULL AND NOT slug = ANY($1::text[])
                RETURNING slug
            ), revoked AS (
                DELETE FROM sessions s USING retired r WHERE s.provider = r.slug RETURNING s.provider
            )
            SELECT
                r.slug::text AS "slug!",
                (SELECT count(*) FROM revoked v WHERE v.provider = r.slug) AS "sessions!"
            FROM retired r
            ORDER BY r.slug
        "#,
        declared as &[&str]
    )
    .fetch_all(pool).await
}

/// Lets a retired provider be declared again
pub(super) async fn reinstate(pool: &PgPool, slug: &ProviderSlug) -> Result<(), ReinstateError> {
    let retired = sqlx::query_scalar!(
        r#"
            UPDATE identity_providers AS pinned SET retired_at = NULL
            FROM (SELECT slug, retired_at FROM identity_providers WHERE slug = $1 FOR UPDATE) AS former
            WHERE pinned.slug = former.slug
            RETURNING former.retired_at IS NOT NULL AS "retired!"
        "#,
        slug.as_str()
    )
    .fetch_optional(pool).await?;
    match retired {
        None => Err(ReinstateError::Unknown(slug.clone())),
        Some(false) => Err(ReinstateError::NotRetired(slug.clone())),
        Some(true) => Ok(()),
    }
}

async fn pin_one(
    pool: &PgPool,
    slug: &ProviderSlug,
    protocol: Protocol,
    anchor: &str,
) -> Result<(), PinError> {
    // No conflict target, so a known slug and a known anchor both fall through to the check
    sqlx::query!(
        "INSERT INTO identity_providers (slug, protocol, anchor) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        slug.as_str(),
        protocol as Protocol,
        anchor
    )
    .execute(pool)
    .await?;

    let pins = sqlx::query!(
        r#"
            SELECT slug::text AS "slug!", anchor, retired_at IS NOT NULL AS "retired!"
            FROM identity_providers
            WHERE slug = $1 OR (protocol = $2 AND anchor = $3)
        "#,
        slug.as_str(),
        protocol as Protocol,
        anchor
    )
    .fetch_all(pool)
    .await?;

    for pin in pins {
        if pin.slug != slug.as_str() {
            return Err(PinError::Renamed {
                anchor: anchor.to_owned(),
                pinned: pin.slug,
                configured: slug.clone(),
            });
        }
        if pin.anchor != anchor {
            return Err(PinError::Repointed {
                slug: slug.clone(),
                pinned: pin.anchor,
                configured: anchor.to_owned(),
            });
        }
        if pin.retired {
            return Err(PinError::Retired(slug.clone()));
        }
    }
    Ok(())
}

/// Moves a slug to what its provider now answers at, keeping its accounts
pub(super) async fn repoint(
    pool: &PgPool,
    slug: &ProviderSlug,
    anchor: &str,
) -> Result<String, RepointError> {
    let former = sqlx::query_scalar!(
        r#"
            UPDATE identity_providers AS pinned SET anchor = $2
            FROM (SELECT slug, anchor FROM identity_providers WHERE slug = $1 FOR UPDATE) AS former
            WHERE pinned.slug = former.slug
            RETURNING former.anchor
        "#,
        slug.as_str(),
        anchor
    )
    .fetch_optional(pool)
    .await
    .map_err(|error| {
        match error
            .as_database_error()
            .and_then(|error| error.constraint())
        {
            Some("identity_providers_protocol_anchor_key") => {
                RepointError::Taken(anchor.to_owned())
            }
            _ => RepointError::Database(error),
        }
    })?;
    former.ok_or_else(|| RepointError::Unknown(slug.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{AccountPolicy, Admission, EmailTrust};
    use crate::fixtures::ANCHOR;
    use crate::session;
    use sqlx::PgPool;

    fn fixture(name: &str) -> String {
        format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn ldap(slug: &str, url: &str, extra: &str) -> String {
        format!(
            r#"
                [ldap]
                slug = "{slug}"
                label = "Test"
                url = "{url}"
                ca_file = "{}"
                base_dn = "dc=pals,dc=local"
                user_attribute = "uid"
                bind_dn = "uid=svc-pals,ou=people,dc=pals,dc=local"
                bind_password_file = "{}"
                lockout_budget = 4
                lockout_window_minutes = 30
                accounts = "enrolled"
                {extra}
            "#,
            fixture("unrelated-ca.pem"),
            fixture("bind-password"),
        )
    }

    fn oidc(slug: &str, issuer: &str, redirect: &str) -> String {
        format!(
            r#"
                [[oidc]]
                slug = "{slug}"
                label = "Test"
                issuer = "{issuer}"
                client_id = "pals"
                client_secret_file = "{}"
                redirect_url = "{redirect}"
                ca_file = "{}"
                accounts = "open"
                emails = "authoritative"
            "#,
            fixture("bind-password"),
            fixture("unrelated-ca.pem"),
        )
    }

    fn dex(slug: &str) -> String {
        let redirect = format!("https://pals.example/api/sessions/oidc/{slug}/callback");
        oidc(slug, "https://dex.example/dex", &redirect)
    }

    fn parsed(text: &str) -> Result<Providers, ConfigError> {
        Providers::parse(text)
    }

    #[test]
    fn ldap_file_parses() {
        let providers = parsed(&ldap("dev", "ldaps://ldap:6360", "")).unwrap();
        assert_eq!(providers.ldap.unwrap().slug().as_str(), "dev");
    }

    #[test]
    fn oidc_only_parses() {
        let providers = parsed(&dex("dex")).unwrap();
        assert!(providers.ldap.is_none());
        assert_eq!(providers.oidc[0].anchor(), "https://dex.example/dex");
    }

    #[test]
    fn blank_label_is_refused() {
        let text = dex("dex").replace(r#"label = "Test""#, r#"label = """#);
        let error = parsed(&text).err().unwrap().to_string();
        assert!(error.contains("invalid provider label"), "{error}");
    }

    #[test]
    fn duplicate_slug_is_refused() {
        let text = ldap("dev", "ldaps://ldap:6360", "") + &dex("dev");
        assert!(matches!(parsed(&text), Err(ConfigError::DuplicateSlug(_))));
    }

    #[test]
    fn http_issuer_is_refused() {
        let text = oidc(
            "dex",
            "http://dex.example/dex",
            "https://pals.example/api/sessions/oidc/dex/callback",
        );
        assert!(matches!(parsed(&text), Err(ConfigError::NotHttps(_))));
    }

    #[test]
    fn foreign_redirect_is_refused() {
        for redirect in [
            "https://pals.example/api/sessions/oidc/other/callback",
            "http://pals.example/api/sessions/oidc/dex/callback",
        ] {
            let text = oidc("dex", "https://dex.example/dex", redirect);
            assert!(
                matches!(parsed(&text), Err(ConfigError::Redirect { .. })),
                "{redirect}"
            );
        }
    }

    #[test]
    fn oidc_admission_is_read() {
        let providers = parsed(&dex("dex")).unwrap();
        let admission = Admission {
            accounts: AccountPolicy::Open,
            emails: EmailTrust::Authoritative,
        };
        assert_eq!(providers.oidc[0].admission(), admission);
    }

    #[test]
    fn ldap_emails_never_vouch() {
        let providers = parsed(&ldap("dev", "ldaps://ldap:6360", "")).unwrap();
        let admission = Admission {
            accounts: AccountPolicy::Enrolled,
            emails: EmailTrust::Informative,
        };
        assert_eq!(providers.ldap.unwrap().admission(), admission);
    }

    #[test]
    fn ldap_email_trust_is_refused() {
        let text = ldap("dev", "ldaps://ldap:6360", r#"emails = "authoritative""#);
        assert!(matches!(parsed(&text), Err(ConfigError::Syntax(_))));
    }

    #[test]
    fn missing_policy_is_refused() {
        for text in [
            ldap("dev", "ldaps://ldap:6360", "").replace(r#"accounts = "enrolled""#, ""),
            dex("dex").replace(r#"accounts = "open""#, ""),
            dex("dex").replace(r#"emails = "authoritative""#, ""),
        ] {
            assert!(
                matches!(parsed(&text), Err(ConfigError::Syntax(_))),
                "{text}"
            );
        }
    }

    #[test]
    fn unknown_policy_is_refused() {
        let text = dex("dex").replace(r#"accounts = "open""#, r#"accounts = "closed""#);
        assert!(matches!(parsed(&text), Err(ConfigError::Syntax(_))));
    }

    #[test]
    fn empty_file_is_refused() {
        assert!(matches!(parsed(""), Err(ConfigError::NoProvider)));
    }

    #[test]
    fn unknown_field_is_refused() {
        let text = ldap("dev", "ldaps://ldap:6360", "port = 1");
        assert!(matches!(parsed(&text), Err(ConfigError::Syntax(_))));
    }

    #[test]
    fn bad_slug_is_refused() {
        let text = ldap("ETS", "ldaps://ldap:6360", "");
        assert!(matches!(parsed(&text), Err(ConfigError::Syntax(_))));
    }

    #[test]
    fn zero_budget_is_refused() {
        let text = ldap("dev", "ldaps://ldap:6360", "")
            .replace("lockout_budget = 4", "lockout_budget = 0");
        assert!(matches!(parsed(&text), Err(ConfigError::Syntax(_))));
    }

    #[test]
    fn ldap_url_is_refused() {
        let text = ldap("dev", "ldap://ldap:3890", "");
        assert!(matches!(parsed(&text), Err(ConfigError::NotLdaps(_))));
    }

    #[test]
    fn url_path_is_refused() {
        let text = ldap("dev", "ldaps://ldap:6360/", "");
        assert!(matches!(parsed(&text), Err(ConfigError::UrlPath(_))));
    }

    #[test]
    fn final_newline_is_dropped() {
        let secret = read_secret(Path::new(&fixture("bind-password"))).unwrap();
        assert_eq!(secret, "test-only");
    }

    #[test]
    fn empty_secret_is_refused() {
        let error = read_secret(Path::new(&fixture("empty-password"))).unwrap_err();
        assert!(matches!(error, ConfigError::EmptySecret(_)));
    }

    #[test]
    fn missing_file_names_it() {
        let path = Path::new("/nonexistent/identity.toml");
        let error = Providers::load(path).err().unwrap();
        assert!(matches!(error, ConfigError::Read { .. }));
        assert!(
            error.to_string().contains("/nonexistent/identity.toml"),
            "{error}"
        );
    }

    #[test]
    fn bad_ca_is_refused() {
        let text = ldap("dev", "ldaps://ldap:6360", "").replace(
            &fixture("unrelated-ca.pem"),
            &format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR")),
        );
        assert!(matches!(
            parsed(&text),
            Err(ConfigError::Certificate { .. })
        ));
    }
    const MOVED: &str = "ldaps://other:6360/dc=pals,dc=local";

    fn declared(slug: &str, url: &str) -> Providers {
        parsed(&ldap(slug, url, "")).unwrap()
    }

    fn dev() -> Providers {
        declared("dev", "ldaps://ldap:6360")
    }

    fn slug(text: &str) -> ProviderSlug {
        text.parse().unwrap()
    }

    async fn pins(pool: &PgPool) -> Vec<(String, String)> {
        sqlx::query_as("SELECT slug::text, anchor FROM identity_providers ORDER BY slug")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[test]
    fn anchor_joins_url_and_base() {
        assert_eq!(dev().ldap.unwrap().anchor(), ANCHOR);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn new_provider_is_pinned(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        assert_eq!(pins(&pool).await, [("dev".into(), ANCHOR.into())]);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn same_pin_passes_again(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        pin(&pool, &dev()).await.unwrap();
        assert_eq!(pins(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn concurrent_pins_agree(pool: PgPool) {
        let providers = dev();
        let (first, second) = tokio::join!(pin(&pool, &providers), pin(&pool, &providers));
        first.unwrap();
        second.unwrap();
        assert_eq!(pins(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn moved_anchor_is_refused(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        let error = pin(&pool, &declared("dev", "ldaps://other:6360"))
            .await
            .unwrap_err();
        let PinError::Repointed {
            pinned, configured, ..
        } = &error
        else {
            panic!("{error}");
        };
        assert_eq!((pinned.as_str(), configured.as_str()), (ANCHOR, MOVED));
        assert!(
            error.to_string().contains("api providers repoint dev"),
            "{error}"
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn renamed_slug_is_refused(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        let error = pin(&pool, &declared("ets", "ldaps://ldap:6360"))
            .await
            .unwrap_err();
        let PinError::Renamed {
            pinned, configured, ..
        } = &error
        else {
            panic!("{error}");
        };
        assert_eq!((pinned.as_str(), configured.as_str()), ("dev", "ets"));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn repoint_moves_anchor(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        let former = repoint(&pool, &slug("dev"), MOVED).await.unwrap();
        assert_eq!(former, ANCHOR);
        pin(&pool, &declared("dev", "ldaps://other:6360"))
            .await
            .unwrap();
        let error = pin(&pool, &dev()).await.unwrap_err();
        assert!(matches!(error, PinError::Repointed { .. }), "{error}");
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn repoint_needs_known_slug(pool: PgPool) {
        let error = repoint(&pool, &slug("dev"), ANCHOR).await.unwrap_err();
        assert!(matches!(error, RepointError::Unknown(_)), "{error}");
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn repoint_to_taken_anchor(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        pin(&pool, &declared("ets", "ldaps://other:6360"))
            .await
            .unwrap();
        let error = repoint(&pool, &slug("ets"), ANCHOR).await.unwrap_err();
        assert!(matches!(error, RepointError::Taken(_)), "{error}");
    }

    fn nothing() -> Providers {
        crate::fixtures::ldap_only(None)
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn undeclared_provider_is_retired(pool: PgPool) {
        let token = crate::fixtures::token(&pool, "alice").await;
        let api = crate::fixtures::as_api(&pool).await;
        let retired = pin(&api, &nothing()).await.unwrap();
        let expected = Retired {
            slug: "dev".into(),
            sessions: 1,
        };
        assert_eq!(retired, [expected]);
        assert_eq!(session::account(&api, &token).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn retiring_is_done_once(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        pin(&pool, &nothing()).await.unwrap();
        assert!(pin(&pool, &nothing()).await.unwrap().is_empty());
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn retired_provider_opens_nothing(pool: PgPool) {
        crate::fixtures::account(&pool, "alice").await;
        pin(&pool, &nothing()).await.unwrap();
        let api = crate::fixtures::as_api(&pool).await;
        let key = crate::fixtures::key("alice");
        assert!(session::open(&api, &key).await.is_err());
    }

    // A session opened while another instance retires its provider
    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn retired_session_is_refused(pool: PgPool) {
        let token = crate::fixtures::token(&pool, "alice").await;
        sqlx::query("UPDATE identity_providers SET retired_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        let api = crate::fixtures::as_api(&pool).await;
        assert_eq!(session::account(&api, &token).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn retired_provider_is_refused(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        pin(&pool, &nothing()).await.unwrap();
        let error = pin(&pool, &dev()).await.unwrap_err();
        assert!(matches!(error, PinError::Retired(_)), "{error}");
        assert!(
            error.to_string().contains("api providers reinstate dev"),
            "{error}"
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn reinstated_provider_pins_again(pool: PgPool) {
        let token = crate::fixtures::token(&pool, "alice").await;
        pin(&pool, &nothing()).await.unwrap();
        reinstate(&pool, &slug("dev")).await.unwrap();
        pin(&pool, &dev()).await.unwrap();
        assert_eq!(session::account(&pool, &token).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn reinstate_needs_known_slug(pool: PgPool) {
        let error = reinstate(&pool, &slug("dev")).await.unwrap_err();
        assert!(matches!(error, ReinstateError::Unknown(_)), "{error}");
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn reinstate_needs_retired(pool: PgPool) {
        pin(&pool, &dev()).await.unwrap();
        let error = reinstate(&pool, &slug("dev")).await.unwrap_err();
        assert!(matches!(error, ReinstateError::NotRetired(_)), "{error}");
    }

    #[test]
    fn declared_covers_both_protocols() {
        let text = format!("{}{}", ldap("dev", "ldaps://ldap:6360", ""), dex("dex"));
        let declared = parsed(&text).unwrap().declared();
        assert_eq!(declared.len(), 2);
        assert_eq!(declared[&slug("dev")].protocol, Protocol::Ldap);
        assert_eq!(declared[&slug("dex")].protocol, Protocol::Oidc);
        assert_eq!(declared[&slug("dex")].emails, EmailTrust::Authoritative);
    }
}
