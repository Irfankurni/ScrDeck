use serde::{Deserialize, Serialize};

/// Streaming and Companion mode settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSettings {
    /// Frame rate target (30, 60, 90, 120 FPS)
    pub fps: u32,
    /// Video bitrate in kilobits per second (e.g. 15000 = 15 Mbps)
    pub bitrate_kbps: u32,
    /// Input-Only mode: disables video stream to save tablet battery & bandwidth >85%
    pub input_only: bool,
    /// Universal clipboard 2-way sync toggle
    pub clipboard_sync_enabled: bool,
    /// Host server running state
    pub server_running: bool,
}

impl Default for HostSettings {
    fn default() -> Self {
        Self {
            fps: 60,
            bitrate_kbps: 15_000,
            input_only: false,
            clipboard_sync_enabled: true,
            server_running: true,
        }
    }
}
