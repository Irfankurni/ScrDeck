use serde::{Deserialize, Serialize};

/// Universal clipboard synchronization packet transmitted over reliable ordered streams
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardPacket {
    /// Plain text or URL clipboard sync
    SyncText {
        seq_id: u64,
        origin_device_id: String,
        text: String,
        timestamp_ms: u64,
    },
    /// Image clipboard sync (e.g. screenshot or copied image)
    SyncImage {
        seq_id: u64,
        origin_device_id: String,
        mime_type: String,
        data: Vec<u8>,
        timestamp_ms: u64,
    },
    /// Acknowledgment of received clipboard data to confirm delivery
    Ack {
        seq_id: u64,
        origin_device_id: String,
    },
}

impl ClipboardPacket {
    /// Returns the sequence ID of the packet
    pub fn seq_id(&self) -> u64 {
        match self {
            Self::SyncText { seq_id, .. } => *seq_id,
            Self::SyncImage { seq_id, .. } => *seq_id,
            Self::Ack { seq_id, .. } => *seq_id,
        }
    }

    /// Returns the origin device ID
    pub fn origin_device_id(&self) -> &str {
        match self {
            Self::SyncText { origin_device_id, .. } => origin_device_id,
            Self::SyncImage { origin_device_id, .. } => origin_device_id,
            Self::Ack { origin_device_id, .. } => origin_device_id,
        }
    }

    /// Helper to prevent echo-loops: returns true if this packet originated from `local_device_id`
    pub fn is_echo(&self, local_device_id: &str) -> bool {
        self.origin_device_id() == local_device_id
    }
}
