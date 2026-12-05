//! Process-wide rustls crypto provider selection for hybrid TLS 1.3 KEX.
//!
//! Uses the maintained `aws-lc-rs` provider so rustls can negotiate
//! `X25519MLKEM768`. No hand-rolled crypto.

use std::sync::Once;

/// Install `aws-lc-rs` as the process default rustls provider.
///
/// Safe to call repeatedly. Required before reqwest builds a rustls client
/// with the `*-no-provider` features, and makes `ClientConfig::builder()`
/// use hybrid-capable defaults for SMTP (`mail-send`).
pub fn install_default_crypto_provider() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // Ignore AlreadyInstalled from another crate/test installing first.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::NamedGroup;

    #[test]
    fn aws_lc_rs_prefers_x25519_mlkem768() {
        install_default_crypto_provider();
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let first = provider
            .kx_groups
            .first()
            .expect("aws-lc-rs provider must advertise at least one KX group");
        assert_eq!(
            first.name(),
            NamedGroup::X25519MLKEM768,
            "hybrid X25519MLKEM768 must be the preferred TLS key exchange"
        );
        assert!(
            provider
                .kx_groups
                .iter()
                .any(|group| group.name() == NamedGroup::X25519MLKEM768),
            "provider must offer X25519MLKEM768"
        );
    }
}
