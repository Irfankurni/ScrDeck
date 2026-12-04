use crate::clipboard::compute_clipboard_hash;
use crate::discovery::{DeviceBrowser, DiscoveredHost};
use crate::error::Error as CoreError;
use crate::protocol::{
    ButtonState, ClipboardPacket, DeviceRole, DisplayMode, FrameType, HandshakeRequest,
    InputPacket, KeyModifiers, MouseButton, VideoCodec, VideoFrameAssembler, PROTOCOL_VERSION,
};
use crate::transport::{DualChannelConnection, QuicClient};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

uniffi::setup_scaffolding!("scrdeck_core");

/// Unified Error type exposed to Kotlin & Swift
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ScrDeckError {
    #[error("Network connection failed: {msg}")]
    Network { msg: String },
    #[error("mDNS Discovery failed: {msg}")]
    Discovery { msg: String },
    #[error("Handshake rejected by host: {reason}")]
    HandshakeRejected { reason: String },
    #[error("Protocol error: {msg}")]
    Protocol { msg: String },
    #[error("Session is closed")]
    SessionClosed,
}

impl From<CoreError> for ScrDeckError {
    fn from(e: CoreError) -> Self {
        match e {
            CoreError::Discovery(msg) => ScrDeckError::Discovery { msg },
            CoreError::Protocol(msg) => ScrDeckError::Protocol { msg },
            CoreError::Tls(msg) => ScrDeckError::Network { msg },
            CoreError::Io(io_err) => ScrDeckError::Network {
                msg: io_err.to_string(),
            },
            CoreError::QuicConnect(err) => ScrDeckError::Network {
                msg: err.to_string(),
            },
            CoreError::QuicConnection(err) => ScrDeckError::Network {
                msg: err.to_string(),
            },
            CoreError::QuicRead(err) => ScrDeckError::Network {
                msg: err.to_string(),
            },
            CoreError::QuicWrite(err) => ScrDeckError::Network {
                msg: err.to_string(),
            },
            CoreError::QuicReadExact(err) => ScrDeckError::Network {
                msg: err.to_string(),
            },
            CoreError::QuicSendDatagram(err) => ScrDeckError::Network {
                msg: err.to_string(),
            },
            CoreError::Serialization(b_err) => ScrDeckError::Protocol {
                msg: b_err.to_string(),
            },
        }
    }
}

/// Discovered host information from LAN mDNS
#[derive(Clone, Debug, uniffi::Record)]
pub struct DiscoveredHostInfo {
    pub instance_name: String,
    pub host_name: String,
    pub ip: String,
    pub port: u16,
    pub os_type: String,
    pub device_name: String,
}

impl From<DiscoveredHost> for DiscoveredHostInfo {
    fn from(h: DiscoveredHost) -> Self {
        // Prefer standard non-loopback IPv4 address over IPv6/loopback
        let ip_str = h
            .addresses
            .iter()
            .find(|a| a.is_ipv4() && !a.is_loopback())
            .or_else(|| h.addresses.iter().find(|a| a.is_ipv4()))
            .or_else(|| h.addresses.first())
            .map(|a| a.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string());

        Self {
            instance_name: h.instance_name,
            host_name: h.host_name,
            ip: ip_str,
            port: h.port,
            os_type: h.os_type,
            device_name: h.device_name,
        }
    }
}

/// mDNS Host Discovery Browser for Mobile
#[derive(uniffi::Object)]
pub struct FfiDeviceBrowser {
    browser: std::sync::Mutex<Option<DeviceBrowser>>,
}

#[uniffi::export]
impl FfiDeviceBrowser {
    #[uniffi::constructor]
    pub fn new() -> Result<Arc<Self>, ScrDeckError> {
        let b = DeviceBrowser::start()?;
        Ok(Arc::new(Self {
            browser: std::sync::Mutex::new(Some(b)),
        }))
    }

    /// Polls for the next discovered host on the LAN
    pub fn poll_host(&self, timeout_ms: u32) -> Result<Option<DiscoveredHostInfo>, ScrDeckError> {
        let guard = self.browser.lock().unwrap();
        if let Some(ref b) = *guard {
            match b.recv_timeout(Duration::from_millis(timeout_ms as u64))? {
                Some(host) => Ok(Some(DiscoveredHostInfo::from(host))),
                None => Ok(None),
            }
        } else {
            Ok(None)
        }
    }

    /// Stops browsing and cleans up mDNS socket
    pub fn stop(&self) {
        let mut guard = self.browser.lock().unwrap();
        if let Some(b) = guard.take() {
            let _ = b.stop();
        }
    }
}

/// Input Key Modifiers for mobile keyboards
#[derive(Clone, Copy, Debug, Default, uniffi::Record)]
pub struct FfiKeyModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub cmd: bool,
}

impl From<FfiKeyModifiers> for KeyModifiers {
    fn from(m: FfiKeyModifiers) -> Self {
        Self {
            ctrl: m.ctrl,
            alt: m.alt,
            shift: m.shift,
            meta: m.cmd,
        }
    }
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum FfiMouseButton {
    Left,
    Right,
    Middle,
}

impl From<FfiMouseButton> for MouseButton {
    fn from(b: FfiMouseButton) -> Self {
        match b {
            FfiMouseButton::Left => MouseButton::Left,
            FfiMouseButton::Right => MouseButton::Right,
            FfiMouseButton::Middle => MouseButton::Middle,
        }
    }
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum FfiButtonState {
    Pressed,
    Released,
}

impl From<FfiButtonState> for ButtonState {
    fn from(s: FfiButtonState) -> Self {
        match s {
            FfiButtonState::Pressed => ButtonState::Pressed,
            FfiButtonState::Released => ButtonState::Released,
        }
    }
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum FfiDisplayMode {
    Extend,
    Mirror,
    InputOnly,
}

impl From<FfiDisplayMode> for DisplayMode {
    fn from(m: FfiDisplayMode) -> Self {
        match m {
            FfiDisplayMode::Extend => DisplayMode::Extend,
            FfiDisplayMode::Mirror => DisplayMode::Mirror,
            FfiDisplayMode::InputOnly => DisplayMode::InputOnly,
        }
    }
}

/// Video Chunk for Hardware Decoder (MediaCodec / VideoToolbox)
#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiVideoChunk {
    pub frame_id: u64,
    pub chunk_index: u32,
    pub total_chunks: u32,
    pub is_keyframe: bool,
    pub width: u32,
    pub height: u32,
    pub payload: Vec<u8>,
}

/// Active Client Session connecting to a Desktop Host
#[derive(uniffi::Object)]
pub struct ScrDeckClientSession {
    runtime: Arc<tokio::runtime::Runtime>,
    connection: DualChannelConnection,
    input_send: Arc<Mutex<quinn::SendStream>>,
    clip_send: Arc<Mutex<quinn::SendStream>>,
    incoming_clip: Arc<Mutex<VecDeque<String>>>,
    is_closed: Arc<AtomicBool>,
    privacy_muted: AtomicBool,
    last_clip_hash: std::sync::atomic::AtomicU64,
    video_assembler: std::sync::Mutex<VideoFrameAssembler>,
}

#[uniffi::export]
impl ScrDeckClientSession {
    /// Connects to a ScrDeck host endpoint over QUIC and performs protocol handshake
    #[uniffi::constructor]
    pub fn connect(
        host_ip: String,
        host_port: u16,
        device_name: String,
        screen_width: u32,
        screen_height: u32,
        scale_factor: f32,
        display_mode: FfiDisplayMode,
        pairing_pin: Option<String>,
        expected_fingerprint: Option<String>,
    ) -> Result<Arc<Self>, ScrDeckError> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| ScrDeckError::Network {
                msg: format!("Failed creating async runtime: {e}"),
            })?;

        let server_addr: SocketAddr = if host_ip.contains(':') && !host_ip.starts_with('[') {
            format!("[{host_ip}]:{host_port}")
                .parse()
                .map_err(|e| ScrDeckError::Network {
                    msg: format!("Invalid host address '[{host_ip}]:{host_port}': {e}"),
                })?
        } else {
            format!("{host_ip}:{host_port}")
                .parse()
                .map_err(|e| ScrDeckError::Network {
                    msg: format!("Invalid host address '{host_ip}:{host_port}': {e}"),
                })?
        };

        let is_closed = Arc::new(AtomicBool::new(false));
        let (connection, input_send, clip_send, incoming_clip) = rt.block_on(async {
            // Bind local client endpoint
            let local_bind: SocketAddr = "0.0.0.0:0".parse().unwrap();
            let normalized_fp = expected_fingerprint
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let client = QuicClient::bind_with_fingerprint(local_bind, normalized_fp)?;
            let conn = client.connect(server_addr, "localhost").await?;

            // 1. Send Handshake
            let (mut hs_send, mut hs_recv) = conn.open_bi().await?;
            let normalized_pin = pairing_pin
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let req = HandshakeRequest {
                version: PROTOCOL_VERSION,
                device_id: format!("client-{}", std::process::id()),
                device_name,
                role: DeviceRole::Client,
                supported_codecs: vec![VideoCodec::H264, VideoCodec::H265],
                screen_width,
                screen_height,
                scale_factor,
                display_mode: display_mode.into(),
                pairing_pin: normalized_pin,
            };
            DualChannelConnection::send_handshake_request(&mut hs_send, &req).await?;
            let res = DualChannelConnection::recv_handshake_response(&mut hs_recv).await?;

            if !res.accepted {
                return Err(ScrDeckError::HandshakeRejected {
                    reason: res.error_message.unwrap_or_else(|| "Unknown".to_string()),
                });
            }

            // 2. Open Dedicated Clipboard bi-directional stream
            let (clip_s, mut clip_r) = conn.open_bi().await?;
            let in_clip = Arc::new(Mutex::new(VecDeque::new()));

            // Spawn background task to receive remote clipboard changes
            let in_clip_clone = Arc::clone(&in_clip);
            tokio::spawn(async move {
                loop {
                    match DualChannelConnection::recv_clipboard(&mut clip_r).await {
                        Ok(ClipboardPacket::SyncText { text, .. }) => {
                            let mut q = in_clip_clone.lock().await;
                            q.push_back(text);
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            });

            // 3. Open Dedicated Input injection stream
            let (input_s, _) = conn.open_bi().await?;

            // Watch underlying QUIC connection for remote close or idle timeout
            let conn_watch = conn.clone();
            let closed_watch = Arc::clone(&is_closed);
            tokio::spawn(async move {
                conn_watch.inner().closed().await;
                closed_watch.store(true, Ordering::Relaxed);
            });

            Ok((
                conn,
                Arc::new(Mutex::new(input_s)),
                Arc::new(Mutex::new(clip_s)),
                in_clip,
            ))
        })?;

        Ok(Arc::new(Self {
            runtime: Arc::new(rt),
            connection,
            input_send,
            clip_send,
            incoming_clip,
            is_closed,
            privacy_muted: AtomicBool::new(false),
            last_clip_hash: std::sync::atomic::AtomicU64::new(0),
            video_assembler: std::sync::Mutex::new(VideoFrameAssembler::new()),
        }))
    }

    /// Sends relative cursor delta (dx, dy)
    pub fn send_cursor_move(&self, dx: f32, dy: f32) -> Result<(), ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }

        let packet = InputPacket::MouseMove {
            x: dx,
            y: dy,
            is_relative: true,
        };
        let input_send = Arc::clone(&self.input_send);

        self.runtime.block_on(async {
            let mut stream = input_send.lock().await;
            DualChannelConnection::send_input(&mut *stream, &packet).await?;
            Ok(())
        })
    }

    /// Sends scroll wheel delta (dx, dy)
    pub fn send_scroll(&self, dx: f32, dy: f32) -> Result<(), ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }

        let packet = InputPacket::MouseScroll {
            delta_x: dx,
            delta_y: dy,
            is_precise: true,
        };
        let input_send = Arc::clone(&self.input_send);

        self.runtime.block_on(async {
            let mut stream = input_send.lock().await;
            DualChannelConnection::send_input(&mut *stream, &packet).await?;
            Ok(())
        })
    }

    /// Sends mouse button event (left/right/middle click)
    pub fn send_mouse_button(
        &self,
        button: FfiMouseButton,
        state: FfiButtonState,
    ) -> Result<(), ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }

        let packet = InputPacket::MouseButton {
            button: button.into(),
            state: state.into(),
        };
        let input_send = Arc::clone(&self.input_send);

        self.runtime.block_on(async {
            let mut stream = input_send.lock().await;
            DualChannelConnection::send_input(&mut *stream, &packet).await?;
            Ok(())
        })
    }

    /// Sends keyboard key event
    pub fn send_key(
        &self,
        key_code: u32,
        state: FfiButtonState,
        modifiers: FfiKeyModifiers,
    ) -> Result<(), ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }

        let packet = InputPacket::Keyboard {
            keycode: key_code,
            scancode: 0,
            state: state.into(),
            modifiers: modifiers.into(),
        };
        let input_send = Arc::clone(&self.input_send);

        self.runtime.block_on(async {
            let mut stream = input_send.lock().await;
            DualChannelConnection::send_input(&mut *stream, &packet).await?;
            Ok(())
        })
    }

    /// Switches active display pipeline mode on the connected host
    pub fn set_display_mode(&self, mode: FfiDisplayMode) -> Result<(), ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }

        let packet = InputPacket::SetDisplayMode(mode.into());
        let input_send = Arc::clone(&self.input_send);

        self.runtime.block_on(async {
            let mut stream = input_send.lock().await;
            DualChannelConnection::send_input(&mut *stream, &packet).await?;
            Ok(())
        })
    }

    /// Sends clipboard text to host (with hash-check loop prevention)
    pub fn send_clipboard(&self, text: String) -> Result<(), ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }
        if self.privacy_muted.load(Ordering::Relaxed) {
            return Ok(());
        }

        let h = compute_clipboard_hash(&text);
        if self.last_clip_hash.swap(h, Ordering::Relaxed) == h {
            // Already sent or received recently, skip loop
            return Ok(());
        }

        let packet = ClipboardPacket::SyncText {
            seq_id: 1,
            origin_device_id: "mobile-client".to_string(),
            text,
            timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        };

        let clip_send = Arc::clone(&self.clip_send);
        self.runtime.block_on(async {
            let mut stream = clip_send.lock().await;
            DualChannelConnection::send_clipboard(&mut *stream, &packet).await?;
            Ok(())
        })
    }

    /// Polls for incoming clipboard sync text from Host PC
    pub fn poll_incoming_clipboard(&self) -> Option<String> {
        if self.privacy_muted.load(Ordering::Relaxed) {
            return None;
        }

        self.runtime.block_on(async {
            let mut q = self.incoming_clip.lock().await;
            let text = q.pop_front()?;
            self.last_clip_hash.store(compute_clipboard_hash(&text), Ordering::Relaxed);
            Some(text)
        })
    }

    /// Polls for the next incoming video chunk or assembled frame from the unreliable datagram channel
    pub fn poll_video_chunk(&self, timeout_ms: u32) -> Result<Option<FfiVideoChunk>, ScrDeckError> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(ScrDeckError::SessionClosed);
        }

        let conn = self.connection.clone();
        self.runtime.block_on(async {
            match tokio::time::timeout(Duration::from_millis(timeout_ms as u64), conn.recv_video_chunk()).await {
                Ok(Ok(chunk)) => {
                    if chunk.total_chunks <= 1 {
                        Ok(Some(FfiVideoChunk {
                            frame_id: chunk.frame_id,
                            chunk_index: chunk.chunk_index as u32,
                            total_chunks: chunk.total_chunks as u32,
                            is_keyframe: chunk.frame_type == FrameType::KeyFrame,
                            width: chunk.width,
                            height: chunk.height,
                            payload: chunk.data,
                        }))
                    } else {
                        let mut assembler = self.video_assembler.lock().unwrap();
                        if let Some(assembled) = assembler.push_chunk(chunk) {
                            Ok(Some(FfiVideoChunk {
                                frame_id: assembled.frame_id,
                                chunk_index: 0,
                                total_chunks: 1,
                                is_keyframe: assembled.frame_type == FrameType::KeyFrame,
                                width: assembled.width,
                                height: assembled.height,
                                payload: assembled.data,
                            }))
                        } else {
                            Ok(None) // Chunk stored; waiting for full frame assembly
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.is_closed.store(true, Ordering::Relaxed);
                    Err(ScrDeckError::from(e))
                }
                Err(_) => Ok(None), // Timeout, no chunk ready
            }
        })
    }

    /// Gets measured Round-Trip Time (RTT) in milliseconds
    pub fn get_rtt_latency_ms(&self) -> f32 {
        self.connection.rtt().as_secs_f32() * 1000.0
    }

    /// Toggles Privacy Mute (pausing 2-way clipboard sync)
    pub fn set_privacy_muted(&self, muted: bool) {
        self.privacy_muted.store(muted, Ordering::Relaxed);
    }

    pub fn is_privacy_muted(&self) -> bool {
        self.privacy_muted.load(Ordering::Relaxed)
    }

    /// Returns true while the underlying QUIC session is still open
    pub fn is_connected(&self) -> bool {
        !self.is_closed.load(Ordering::Relaxed)
    }

    /// Disconnects the session cleanly
    pub fn disconnect(&self) {
        if !self.is_closed.swap(true, Ordering::Relaxed) {
            self.connection.close(0, "client_disconnected");
        }
    }
}

/// Helper function to retrieve version
#[uniffi::export]
pub fn scrdeck_core_version() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}
