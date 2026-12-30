use reqwest::{Certificate, Client, ClientBuilder};
use std::sync::LazyLock;

/// Bundled Mozilla roots, so the static binary also works on systems without
/// a CA store (OpenWrt, minimal containers).
static ROOTS: LazyLock<Vec<Certificate>> = LazyLock::new(|| {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .filter_map(|der| Certificate::from_der(der).ok())
        .collect()
});

/// Install the process-wide rustls crypto provider. Call once before any
/// client is built.
///
/// ring is deprecated by rustls only for lacking post-quantum key exchange,
/// which a speed test does not need; it cross-compiles to musl and Windows
/// without extra tooling, unlike aws-lc-rs.
#[allow(deprecated)]
pub fn init_tls() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

pub fn builder() -> ClientBuilder {
    Client::builder().tls_certs_only(ROOTS.iter().cloned())
}
