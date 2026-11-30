use super::connection::DualChannelConnection;
use super::tls::{cert_fingerprint_sha256, configure_server, generate_self_signed_cert};
use crate::error::Result;
use std::net::SocketAddr;

/// QUIC server endpoint for ScrDeck Host
pub struct QuicServer {
    endpoint: quinn::Endpoint,
    cert_fingerprint: String,
}

impl QuicServer {
    /// Binds the QUIC server endpoint to `addr` using newly generated self-signed TLS certificates
    pub fn bind(addr: SocketAddr) -> Result<Self> {
        let (certs, key) = generate_self_signed_cert()?;
        let cert_fingerprint = certs
            .first()
            .map(cert_fingerprint_sha256)
            .unwrap_or_default();
        let server_config = configure_server(certs, key)?;
        let endpoint = quinn::Endpoint::server(server_config, addr)?;
        Ok(Self {
            endpoint,
            cert_fingerprint,
        })
    }

    /// Returns the SHA-256 hex fingerprint of the server's active TLS certificate
    pub fn cert_fingerprint(&self) -> &str {
        &self.cert_fingerprint
    }

    /// Returns the local socket address this server is listening on
    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.endpoint.local_addr().map_err(Into::into)
    }

    /// Accepts the next incoming client connection and returns a DualChannelConnection
    pub async fn accept(&self) -> Result<DualChannelConnection> {
        let incoming = self
            .endpoint
            .accept()
            .await
            .ok_or_else(|| crate::error::Error::QuicConnection(quinn::ConnectionError::LocallyClosed))?;

        let connection = incoming.await?;
        Ok(DualChannelConnection::new(connection))
    }

    /// Gracefully closes the server endpoint
    pub fn close(&self) {
        self.endpoint.close(quinn::VarInt::from_u32(0), b"server_shutdown");
    }
}
