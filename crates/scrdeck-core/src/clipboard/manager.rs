#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::backend::ArboardClipboard;
use super::backend::ClipboardBackend;
use crate::error::Result;
use crate::protocol::ClipboardPacket;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Computes a 64-bit hash of clipboard text for loop prevention
pub fn compute_clipboard_hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Universal Clipboard Manager with hash-based loop-prevention
pub struct ClipboardManager<B: ClipboardBackend = ArboardClipboard> {
    backend: B,
    device_id: String,
    last_synced_hash: u64,
    last_remote_hash: u64,
    seq_id: u64,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
/// Universal Clipboard Manager with hash-based loop-prevention
pub struct ClipboardManager<B: ClipboardBackend = super::backend::MockClipboard> {
    backend: B,
    device_id: String,
    last_synced_hash: u64,
    last_remote_hash: u64,
    seq_id: u64,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl ClipboardManager<ArboardClipboard> {
    /// Creates a ClipboardManager with the default OS arboard backend
    pub fn new(device_id: impl Into<String>) -> Self {
        Self::with_backend(device_id, ArboardClipboard::new())
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
impl ClipboardManager<super::backend::MockClipboard> {
    /// Creates a ClipboardManager with mock backend for mobile platforms
    pub fn new(device_id: impl Into<String>) -> Self {
        Self::with_backend(device_id, super::backend::MockClipboard::new())
    }
}

impl<B: ClipboardBackend> ClipboardManager<B> {
    /// Creates a ClipboardManager with a specific backend (e.g. MockClipboard)
    pub fn with_backend(device_id: impl Into<String>, backend: B) -> Self {
        Self {
            backend,
            device_id: device_id.into(),
            last_synced_hash: 0,
            last_remote_hash: 0,
            seq_id: 0,
        }
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn last_synced_hash(&self) -> u64 {
        self.last_synced_hash
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Checks the local clipboard for user changes.
    /// Returns `Some(ClipboardPacket::SyncText)` if a new local copy was detected.
    /// If the content matches the last synced hash or last remote hash, returns `None` (preventing infinite loop).
    pub fn check_local_change(&mut self) -> Result<Option<ClipboardPacket>> {
        match self.backend.get_text() {
            Ok(text) => {
                if text.is_empty() {
                    return Ok(None);
                }

                let hash = compute_clipboard_hash(&text);

                // LOOP PREVENTION: If hash is identical to what we already broadcasted
                // or identical to what we recently received from remote, do NOT re-emit!
                if hash == self.last_synced_hash || hash == self.last_remote_hash {
                    return Ok(None);
                }

                self.last_synced_hash = hash;
                self.seq_id = self.seq_id.wrapping_add(1);

                let timestamp_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;

                tracing::info!(
                    "Local clipboard changed ({} chars, hash {hash}). Broadcasting SyncText.",
                    text.len()
                );

                Ok(Some(ClipboardPacket::SyncText {
                    seq_id: self.seq_id,
                    origin_device_id: self.device_id.clone(),
                    text,
                    timestamp_ms,
                }))
            }
            Err(_) => Ok(None),
        }
    }

    /// Handles an incoming ClipboardPacket from a remote peer.
    /// Applies hash-based check to prevent echo loops.
    /// Returns `Some(ClipboardPacket::Ack)` if accepted.
    pub fn handle_remote_packet(
        &mut self,
        packet: &ClipboardPacket,
    ) -> Result<Option<ClipboardPacket>> {
        // Drop self-echo packets
        if packet.is_echo(&self.device_id) {
            tracing::debug!("Dropped echo packet originating from this device");
            return Ok(None);
        }

        match packet {
            ClipboardPacket::SyncText {
                seq_id,
                origin_device_id,
                text,
                ..
            } => {
                let hash = compute_clipboard_hash(text);

                // LOOP PREVENTION: If the incoming hash matches what is already in our clipboard,
                // do not write to OS clipboard again (which would trigger OS clipboard watchers).
                if hash == self.last_synced_hash || hash == self.last_remote_hash {
                    tracing::debug!(
                        "Ignoring redundant SyncText (hash {hash}) already present in clipboard"
                    );
                    return Ok(Some(ClipboardPacket::Ack {
                        seq_id: *seq_id,
                        origin_device_id: self.device_id.clone(),
                    }));
                }

                // Update tracked hashes before setting clipboard so our own watcher won't re-emit
                self.last_remote_hash = hash;
                self.last_synced_hash = hash;

                if let Err(e) = self.backend.set_text(text) {
                    tracing::warn!("Failed writing remote text to OS clipboard: {e}");
                } else {
                    tracing::info!(
                        "Successfully synced remote clipboard from {origin_device_id} ({} chars)",
                        text.len()
                    );
                }

                Ok(Some(ClipboardPacket::Ack {
                    seq_id: *seq_id,
                    origin_device_id: self.device_id.clone(),
                }))
            }
            ClipboardPacket::Ack {
                seq_id,
                origin_device_id,
            } => {
                tracing::debug!("Received clipboard ACK for seq {seq_id} from {origin_device_id}");
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}
