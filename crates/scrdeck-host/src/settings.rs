use scrdeck_core::protocol::DisplayMode;
use serde::{Deserialize, Serialize};

/// Streaming and Companion mode settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSettings {
    /// Frame rate target (30, 60, 90, 120 FPS)
    pub fps: u32,
    /// Video bitrate in kilobits per second (e.g. 15000 = 15 Mbps)
    pub bitrate_kbps: u32,
    /// Active display pipeline mode (Extend, Mirror, Input-Only)
    #[serde(default)]
    pub display_mode: DisplayMode,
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
            display_mode: DisplayMode::Extend,
            input_only: false,
            clipboard_sync_enabled: true,
            server_running: true,
        }
    }
}

impl HostSettings {
    /// Synchronizes `display_mode` and `input_only` consistently.
    pub fn sync_mode(&mut self) {
        if self.input_only {
            self.display_mode = DisplayMode::InputOnly;
        } else if self.display_mode == DisplayMode::InputOnly {
            self.display_mode = DisplayMode::Extend;
        }
    }

    pub fn set_display_mode(&mut self, mode: DisplayMode) {
        self.display_mode = mode;
        self.input_only = mode == DisplayMode::InputOnly;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_host_settings_display_mode_sync() {
        let mut s = HostSettings::default();
        assert_eq!(s.display_mode, DisplayMode::Extend);
        assert!(!s.input_only);

        s.set_display_mode(DisplayMode::InputOnly);
        assert!(s.input_only);

        s.set_display_mode(DisplayMode::Mirror);
        assert!(!s.input_only);
        assert_eq!(s.display_mode, DisplayMode::Mirror);

        s.input_only = true;
        s.sync_mode();
        assert_eq!(s.display_mode, DisplayMode::InputOnly);
    }
}
