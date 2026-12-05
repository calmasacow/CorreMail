//! Process-wide rustls crypto provider for hybrid TLS 1.3 KEX and ML-DSA-aware
//! certificate signature verification.
//!
//! Uses the maintained `aws-lc-rs` provider (no hand-rolled crypto):
//! - Key exchange prefers `X25519MLKEM768`.
//! - Signature scheme advertising prefers ML-DSA, then P-384 / RSA-SHA384
//!   stopgaps, then remaining classical schemes for Web PKI / mail interop.

use std::sync::{Once, OnceLock};

use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::SignatureScheme;

/// Handshake signature schemes in preference order.
///
/// `mapping` order is advertised to peers; certificate-chain verification still
/// accepts every algorithm in the provider's `all` list (including classical
/// Web PKI peers). RSA key size is not filtered here: rustls/webpki accept
/// RSA 2048–8192, so RSA-3072 is a minting/ops stopgap, not a client reject list.
const PREFERRED_SIG_SCHEMES: &[SignatureScheme] = &[
    // PQ signatures (private PKI / future peers)
    SignatureScheme::ML_DSA_65,
    SignatureScheme::ML_DSA_87,
    SignatureScheme::ML_DSA_44,
    // Allowed classical stopgaps
    SignatureScheme::ECDSA_NISTP384_SHA384,
    SignatureScheme::RSA_PSS_SHA384,
    SignatureScheme::RSA_PKCS1_SHA384,
    // Classical Web PKI / mail peer interop (still required today)
    SignatureScheme::ECDSA_NISTP256_SHA256,
    SignatureScheme::ECDSA_NISTP521_SHA512,
    SignatureScheme::ED25519,
    SignatureScheme::RSA_PSS_SHA512,
    SignatureScheme::RSA_PSS_SHA256,
    SignatureScheme::RSA_PKCS1_SHA512,
    SignatureScheme::RSA_PKCS1_SHA256,
];

/// `aws-lc-rs` provider with hybrid KEX defaults and ML-DSA-first signature preference.
pub fn crypto_provider() -> CryptoProvider {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.signature_verification_algorithms = mldsa_preferring_sig_algs();
    provider
}

/// Install [`crypto_provider`] as the process default rustls provider.
///
/// Safe to call repeatedly. Required before reqwest builds a rustls client
/// with the `*-no-provider` features, and makes `ClientConfig::builder()`
/// use hybrid-capable defaults for SMTP (`mail-send`).
pub fn install_default_crypto_provider() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // Ignore AlreadyInstalled from another crate/test installing first.
        let _ = crypto_provider().install_default();
    });
}

fn mldsa_preferring_sig_algs() -> WebPkiSupportedAlgorithms {
    static ALGS: OnceLock<WebPkiSupportedAlgorithms> = OnceLock::new();
    *ALGS.get_or_init(|| {
        let base = rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms;
        let mut ordered = Vec::with_capacity(base.mapping.len());
        for &scheme in PREFERRED_SIG_SCHEMES {
            if let Some((_, algs)) = base.mapping.iter().find(|(s, _)| *s == scheme) {
                ordered.push((scheme, *algs));
            }
        }
        for &(scheme, algs) in base.mapping.iter() {
            if !ordered.iter().any(|(s, _)| *s == scheme) {
                ordered.push((scheme, algs));
            }
        }
        WebPkiSupportedAlgorithms {
            all: base.all,
            mapping: Box::leak(ordered.into_boxed_slice()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::NamedGroup;

    #[test]
    fn aws_lc_rs_prefers_x25519_mlkem768() {
        install_default_crypto_provider();
        let provider = crypto_provider();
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

    #[test]
    fn provider_verifies_and_prefers_ml_dsa() {
        let provider = crypto_provider();
        let schemes = provider
            .signature_verification_algorithms
            .supported_schemes();

        for scheme in [
            SignatureScheme::ML_DSA_44,
            SignatureScheme::ML_DSA_65,
            SignatureScheme::ML_DSA_87,
        ] {
            assert!(
                schemes.contains(&scheme),
                "aws-lc-rs must verify {scheme:?} certificates"
            );
        }

        assert_eq!(
            schemes.first().copied(),
            Some(SignatureScheme::ML_DSA_65),
            "ML-DSA-65 must be the preferred advertised signature scheme"
        );

        let ml_dsa_end = schemes
            .iter()
            .position(|s| {
                !matches!(
                    s,
                    SignatureScheme::ML_DSA_44
                        | SignatureScheme::ML_DSA_65
                        | SignatureScheme::ML_DSA_87
                )
            })
            .expect("classical stopgaps must remain after ML-DSA");
        assert!(
            schemes[..ml_dsa_end].iter().all(|s| matches!(
                s,
                SignatureScheme::ML_DSA_44
                    | SignatureScheme::ML_DSA_65
                    | SignatureScheme::ML_DSA_87
            )),
            "ML-DSA schemes must occupy the highest preferences"
        );
        assert_eq!(
            schemes.get(ml_dsa_end).copied(),
            Some(SignatureScheme::ECDSA_NISTP384_SHA384),
            "P-384 must be the first classical stopgap after ML-DSA"
        );
        assert!(
            schemes.contains(&SignatureScheme::ECDSA_NISTP256_SHA256),
            "P-256 must remain available for Web PKI / mail peer interop"
        );
        assert!(
            schemes.contains(&SignatureScheme::RSA_PSS_SHA384)
                || schemes.contains(&SignatureScheme::RSA_PKCS1_SHA384),
            "RSA-SHA384 stopgap (covers RSA-3072 peers) must remain available"
        );
    }
}
