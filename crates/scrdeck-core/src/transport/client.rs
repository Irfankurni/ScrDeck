use super::connection::DualChannelConnection;
use super::tls::configure_client_with_fingerprint;
use crate::error::Result;
use std::net::SocketAddr;

/// QUIC client endpoint for ScrDeck Client
pub struct QuicClient {
    endpoint: quinn::Endpoint,
}

impl QuicClient {
    /// Creates a QUIC client endpoint bound to `bind_addr` (e.g. `127.0.0.1:0` or `0.0.0.0:0`)
    pub fn bind(bind_addr: SocketAddr) -> Result<Self> {
        Self::bind_with_fingerprint(bind_addr, None)
    }

    /// Creates a QUIC client endpoint that pins the server certificate's SHA-256 fingerprint
    pub fn bind_with_fingerprint(
        bind_addr: SocketAddr,
        expected_fingerprint: Option<String>,
    ) -> Result<Self> {
        let client_config = configure_client_with_fingerprint(expected_fingerprint)?;
        let mut endpoint = quinn::Endpoint::client(bind_addr)?;
        endpoint.set_default_client_config(client_config);
        Ok(Self { endpoint })
    }

    /// Returns the local socket address this client is bound to
    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.endpoint.local_addr().map_err(Into::into)
    }

    /// Initiates a connection to a ScrDeck server
    pub async fn connect(
        &self,
        server_addr: SocketAddr,
        server_name: &str,
    ) -> Result<DualChannelConnection> {
        let connecting = self.endpoint.connect(server_addr, server_name)?;
        let connection = connecting.await?;
        Ok(DualChannelConnection::new(connection))
    }

    /// Gracefully closes the client endpoint
    pub fn close(&self) {
        self.endpoint.close(quinn::VarInt::from_u32(0), b"client_shutdown");
    }
}
