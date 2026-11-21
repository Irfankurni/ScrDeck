use crate::error::{Error, Result};
use crate::protocol::{deserialize_packet, serialize_packet};
use serde::{de::DeserializeOwned, Serialize};

/// Maximum message frame size allowed on reliable streams (64 MB)
pub const MAX_FRAME_SIZE: u32 = 64 * 1024 * 1024;

/// Writes a length-prefixed packet to a QUIC send stream
pub async fn write_framed<T: Serialize>(
    stream: &mut quinn::SendStream,
    packet: &T,
) -> Result<()> {
    let payload = serialize_packet(packet)?;
    let len = payload.len() as u32;

    if len > MAX_FRAME_SIZE {
        return Err(Error::Protocol(format!(
            "Packet size {len} exceeds MAX_FRAME_SIZE {MAX_FRAME_SIZE}"
        )));
    }

    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(&payload).await?;
    Ok(())
}

/// Reads a length-prefixed packet from a QUIC receive stream
pub async fn read_framed<T: DeserializeOwned>(
    stream: &mut quinn::RecvStream,
) -> Result<T> {
    let mut len_bytes = [0u8; 4];
    stream.read_exact(&mut len_bytes).await?;
    let len = u32::from_be_bytes(len_bytes);

    if len > MAX_FRAME_SIZE {
        return Err(Error::Protocol(format!(
            "Incoming frame size {len} exceeds MAX_FRAME_SIZE {MAX_FRAME_SIZE}"
        )));
    }

    let mut buffer = vec![0u8; len as usize];
    stream.read_exact(&mut buffer).await?;
    deserialize_packet(&buffer)
}
