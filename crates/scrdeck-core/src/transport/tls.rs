use crate::error::{Error, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::sync::Arc;

/// Constant-time byte-slice equality check without secret-dependent early exit.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes lowercase hex SHA-256 fingerprint of a DER-encoded X.509 certificate.
pub fn cert_fingerprint_sha256(cert: &CertificateDer<'_>) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, cert.as_ref());
    let mut hex = String::with_capacity(digest.as_ref().len() * 2);
    for b in digest.as_ref() {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Generates a self-signed certificate and private key for ScrDeck QUIC connections
pub fn generate_self_signed_cert() -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>)> {
    let subject_alt_names = vec!["localhost".to_string(), "scrdeck.local".to_string()];
    let cert = rcgen::generate_simple_self_signed(subject_alt_names)
        .map_err(|e| Error::Tls(format!("Failed to generate self-signed cert: {e}")))?;

    let cert_der = cert.cert.der().to_vec();
    let key_der = cert.signing_key.serialize_der();

    let certs = vec![CertificateDer::from(cert_der)];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));

    Ok((certs, key))
}

/// Builds a quinn `ServerConfig` using self-signed TLS credentials
pub fn configure_server(
    certs: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<quinn::ServerConfig> {
    let mut server_crypto = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| Error::Tls(format!("Failed to build ServerConfig: {e}")))?;

    server_crypto.alpn_protocols = vec![b"scrdeck-quic-v1".to_vec()];

    let mut server_config = quinn::ServerConfig::with_crypto(Arc::new(
        quinn::crypto::rustls::QuicServerConfig::try_from(server_crypto)
            .map_err(|e| Error::Tls(format!("Failed to create QuicServerConfig: {e}")))?,
    ));

    // Configure transport parameters (enable datagrams!)
    let mut transport = quinn::TransportConfig::default();
    transport.max_idle_timeout(Some(std::time::Duration::from_secs(10).try_into().unwrap()));
    transport.datagram_receive_buffer_size(Some(1024 * 1024 * 8)); // 8 MB datagram receive buffer
    server_config.transport_config(Arc::new(transport));

    Ok(server_config)
}

/// Certificate verifier for self-signed ScrDeck QUIC peers.
///
/// Always verifies TLS 1.2/1.3 handshake signatures using `ring`. When an expected
/// SHA-256 certificate fingerprint is provided (e.g. from QR pairing), it enforces
/// constant-time pinning against the server's leaf certificate.
#[derive(Debug)]
struct PinnedServerVerification {
    expected_fingerprint: Option<String>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl PinnedServerVerification {
    fn new(expected_fingerprint: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            expected_fingerprint: expected_fingerprint.map(|fp| fp.trim().to_ascii_lowercase()),
            provider: Arc::new(rustls::crypto::ring::default_provider()),
        })
    }
}

impl rustls::client::danger::ServerCertVerifier for PinnedServerVerification {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> std::result::Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        if let Some(expected) = &self.expected_fingerprint {
            let actual = cert_fingerprint_sha256(end_entity);
            if !constant_time_eq(actual.as_bytes(), expected.as_bytes()) {
                return Err(rustls::Error::InvalidCertificate(
                    rustls::CertificateError::BadSignature,
                ));
            }
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Builds a quinn `ClientConfig` with TLS signature verification and optional SHA-256 cert pinning
pub fn configure_client_with_fingerprint(
    expected_fingerprint: Option<String>,
) -> Result<quinn::ClientConfig> {
    let mut client_crypto = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| Error::Tls(format!("Failed to set TLS protocol versions: {e}")))?
    .dangerous()
    .with_custom_certificate_verifier(PinnedServerVerification::new(expected_fingerprint))
    .with_no_client_auth();

    client_crypto.alpn_protocols = vec![b"scrdeck-quic-v1".to_vec()];

    let mut client_config = quinn::ClientConfig::new(Arc::new(
        quinn::crypto::rustls::QuicClientConfig::try_from(client_crypto)
            .map_err(|e| Error::Tls(format!("Failed to create QuicClientConfig: {e}")))?,
    ));

    let mut transport = quinn::TransportConfig::default();
    transport.max_idle_timeout(Some(std::time::Duration::from_secs(10).try_into().unwrap()));
    transport.datagram_receive_buffer_size(Some(1024 * 1024 * 8));
    client_config.transport_config(Arc::new(transport));

    Ok(client_config)
}

/// Builds a quinn `ClientConfig` without certificate fingerprint pinning (signature verification still enforced).
pub fn configure_client() -> Result<quinn::ClientConfig> {
    configure_client_with_fingerprint(None)
}
