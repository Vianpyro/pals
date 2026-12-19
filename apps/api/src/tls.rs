//! The TLS of every connection the api opens, on aws-lc-rs for its post-quantum key exchange

use std::{path::Path, sync::Arc};

use rustls::{
    ClientConfig, RootCertStore,
    crypto::aws_lc_rs,
    pki_types::{CertificateDer, pem::PemObject},
};

use super::providers::ConfigError;

/// Trusts only the certificates of a PEM file, and refuses a file that holds none
pub(super) fn pinned(ca_file: &Path) -> Result<ClientConfig, ConfigError> {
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
    client(roots).map_err(|error| refused(error.to_string()))
}

/// Trusts the host's certificate authorities
pub(super) fn native() -> Result<ClientConfig, ConfigError> {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    client(roots).map_err(|error| ConfigError::Http(error.to_string()))
}

// Names its provider, since reqwest without one would read a process default nobody installs
pub(super) fn client(roots: RootCertStore) -> Result<ClientConfig, rustls::Error> {
    Ok(
        ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ca_file_is_read() {
        let ca = format!("{}/fixtures/unrelated-ca.pem", env!("CARGO_MANIFEST_DIR"));
        assert!(pinned(Path::new(&ca)).is_ok());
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
}
