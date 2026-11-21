use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("Serialization error: {0}")]
    Serialization(#[from] bincode::Error),

    #[error("QUIC connection error: {0}")]
    QuicConnect(#[from] quinn::ConnectError),

    #[error("QUIC connection lost: {0}")]
    QuicConnection(#[from] quinn::ConnectionError),

    #[error("QUIC read error: {0}")]
    QuicRead(#[from] quinn::ReadError),

    #[error("QUIC write error: {0}")]
    QuicWrite(#[from] quinn::WriteError),

    #[error("QUIC read exact error: {0}")]
    QuicReadExact(#[from] quinn::ReadExactError),

    #[error("QUIC send datagram error: {0}")]
    QuicSendDatagram(#[from] quinn::SendDatagramError),

    #[error("TLS configuration error: {0}")]
    Tls(String),

    #[error("Discovery error: {0}")]
    Discovery(String),

    #[error("Protocol error: {0}")]
    Protocol(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
