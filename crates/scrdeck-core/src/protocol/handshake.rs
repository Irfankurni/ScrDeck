use super::video::VideoCodec;
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

/// Display pipeline mode requested for a ScrDeck session
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    /// Extend host desktop to client (secondary / virtual display)
    #[default]
    Extend,
    /// Mirror host primary display to client
    Mirror,
    /// Input-Only companion mode (disable display video streaming)
    InputOnly,
}

/// Device role in the ScrDeck connection
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceRole {
    /// PC/Laptop streaming display and receiving HID/clipboard
    Host,
    /// Tablet/Mobile receiving display and sending HID/clipboard
    Client,
}

/// Initial handshake request sent immediately after QUIC connection is established
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandshakeRequest {
    pub version: u32,
    pub device_id: String,
    pub device_name: String,
    pub role: DeviceRole,
    pub supported_codecs: Vec<VideoCodec>,
    pub screen_width: u32,
    pub screen_height: u32,
    pub scale_factor: f32,
    pub display_mode: DisplayMode,
    /// Pairing PIN presented by the client for host authentication
    pub pairing_pin: Option<String>,
}

/// Handshake response sent in reply to HandshakeRequest
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakeResponse {
    pub accepted: bool,
    pub session_id: String,
    pub negotiated_codec: Option<VideoCodec>,
    pub error_message: Option<String>,
}
