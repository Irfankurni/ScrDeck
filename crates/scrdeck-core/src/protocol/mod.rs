pub mod clipboard;
pub mod handshake;
pub mod input;
pub mod video;

pub use clipboard::ClipboardPacket;
pub use handshake::{
    DeviceRole, DisplayMode, HandshakeRequest, HandshakeResponse, PROTOCOL_VERSION,
};
pub use input::{
    ButtonState, InputPacket, KeyModifiers, MouseButton, SwipeDirection, TouchPhase,
    TouchpadGesture,
};
pub use video::{AssembledVideoFrame, FrameType, VideoChunkPacket, VideoCodec, VideoFrameAssembler};

use crate::error::Result;
use serde::{de::DeserializeOwned, Serialize};

/// Serialize any ScrDeck protocol packet to binary bytes using bincode
pub fn serialize_packet<T: Serialize>(packet: &T) -> Result<Vec<u8>> {
    bincode::serde::encode_to_vec(packet, bincode::config::standard())
        .map_err(|e| crate::error::Error::Serialization(e.to_string()))
}

/// Deserialize binary bytes to a ScrDeck protocol packet using bincode
pub fn deserialize_packet<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let (packet, _) = bincode::serde::decode_from_slice(bytes, bincode::config::standard())
        .map_err(|e| crate::error::Error::Serialization(e.to_string()))?;
    Ok(packet)
}
