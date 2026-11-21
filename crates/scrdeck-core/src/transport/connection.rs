use crate::error::Result;
use crate::protocol::{
    clipboard::ClipboardPacket,
    deserialize_packet,
    handshake::{HandshakeRequest, HandshakeResponse},
    input::InputPacket,
    serialize_packet,
    video::VideoChunkPacket,
};
use crate::transport::framer::{read_framed, write_framed};
use bytes::Bytes;
use std::net::SocketAddr;
use std::time::Duration;

/// Dual-channel connection wrapping a QUIC connection
/// Provides unreliable datagrams for video and reliable streams for input & clipboard
#[derive(Clone, Debug)]
pub struct DualChannelConnection {
    connection: quinn::Connection,
}

impl DualChannelConnection {
    pub fn new(connection: quinn::Connection) -> Self {
        Self { connection }
    }

    /// Access underlying quinn connection
    pub fn inner(&self) -> &quinn::Connection {
        &self.connection
    }

    pub fn remote_address(&self) -> SocketAddr {
        self.connection.remote_address()
    }

    pub fn rtt(&self) -> Duration {
        self.connection.rtt()
    }

    pub fn close(&self, error_code: u32, reason: &str) {
        self.connection.close(
            quinn::VarInt::from_u32(error_code),
            reason.as_bytes(),
        );
    }

    // ==========================================
    // CHANNEL 1: Unreliable Datagrams (Video)
    // ==========================================

    /// Sends a video chunk via unreliable datagram.
    /// If the network is congested or the packet is dropped, it will not be retransmitted,
    /// preventing head-of-line blocking for live display streaming.
    pub fn send_video_chunk(&self, chunk: &VideoChunkPacket) -> Result<()> {
        let serialized = serialize_packet(chunk)?;
        self.connection
            .send_datagram(Bytes::from(serialized))
            .map_err(Into::into)
    }

    /// Receives a video chunk from the unreliable datagram channel
    pub async fn recv_video_chunk(&self) -> Result<VideoChunkPacket> {
        let datagram_bytes = self.connection.read_datagram().await?;
        deserialize_packet(&datagram_bytes)
    }

    // ==========================================
    // CHANNEL 2: Reliable Streams (Input / Sync)
    // ==========================================

    /// Opens a new bidirectional reliable stream
    pub async fn open_bi(&self) -> Result<(quinn::SendStream, quinn::RecvStream)> {
        let (send, recv) = self.connection.open_bi().await?;
        Ok((send, recv))
    }

    /// Accepts an incoming bidirectional reliable stream
    pub async fn accept_bi(&self) -> Result<(quinn::SendStream, quinn::RecvStream)> {
        let (send, recv) = self.connection.accept_bi().await?;
        Ok((send, recv))
    }

    /// Sends an input packet over a reliable send stream
    pub async fn send_input(
        stream: &mut quinn::SendStream,
        packet: &InputPacket,
    ) -> Result<()> {
        write_framed(stream, packet).await
    }

    /// Receives an input packet from a reliable receive stream
    pub async fn recv_input(stream: &mut quinn::RecvStream) -> Result<InputPacket> {
        read_framed(stream).await
    }

    /// Sends a clipboard packet over a reliable send stream
    pub async fn send_clipboard(
        stream: &mut quinn::SendStream,
        packet: &ClipboardPacket,
    ) -> Result<()> {
        write_framed(stream, packet).await
    }

    /// Receives a clipboard packet from a reliable receive stream
    pub async fn recv_clipboard(stream: &mut quinn::RecvStream) -> Result<ClipboardPacket> {
        read_framed(stream).await
    }

    /// Sends a handshake request
    pub async fn send_handshake_request(
        stream: &mut quinn::SendStream,
        req: &HandshakeRequest,
    ) -> Result<()> {
        write_framed(stream, req).await
    }

    /// Receives a handshake request
    pub async fn recv_handshake_request(
        stream: &mut quinn::RecvStream,
    ) -> Result<HandshakeRequest> {
        read_framed(stream).await
    }

    /// Sends a handshake response
    pub async fn send_handshake_response(
        stream: &mut quinn::SendStream,
        res: &HandshakeResponse,
    ) -> Result<()> {
        write_framed(stream, res).await
    }

    /// Receives a handshake response
    pub async fn recv_handshake_response(
        stream: &mut quinn::RecvStream,
    ) -> Result<HandshakeResponse> {
        read_framed(stream).await
    }
}
