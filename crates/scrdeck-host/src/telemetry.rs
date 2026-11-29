use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Telemetry metrics representing the live encoder & transport pipeline
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TelemetryMetrics {
    /// Live frames per second (FPS) produced by the encoder and delivered to the transport
    pub fps: f32,
    /// Measured round-trip time latency (RTT) in milliseconds
    pub latency_ms: f32,
    /// Live transmission bitrate in kilobits per second (kbps)
    pub bitrate_kbps: u32,
    /// Connected client device name (if any active session)
    pub client_name: Option<String>,
    /// Connected client operating system (e.g. iPadOS, Android)
    pub client_os: Option<String>,
    /// Connection medium ("USB 3.2 • 0-LAG" or "Wi-Fi 5GHz")
    pub connection_type: String,
    /// Whether an active display streaming session is in progress
    pub is_streaming: bool,
    /// Total video frames sent since session start
    pub frames_sent: u64,
    /// Total bytes sent over transport
    pub bytes_sent: u64,
}

impl Default for TelemetryMetrics {
    fn default() -> Self {
        Self {
            fps: 0.0,
            latency_ms: 0.0,
            bitrate_kbps: 0,
            client_name: None,
            client_os: None,
            connection_type: "STANDBY".to_string(),
            is_streaming: false,
            frames_sent: 0,
            bytes_sent: 0,
        }
    }
}

/// Thread-safe tracker to accumulate pipeline events and compute live rates
pub struct TelemetryTracker {
    frames_count: AtomicU64,
    bytes_count: AtomicU64,
    last_tick: std::sync::Mutex<Instant>,
    last_frames: AtomicU64,
    last_bytes: AtomicU64,
    metrics: Arc<tokio::sync::RwLock<TelemetryMetrics>>,
}

impl TelemetryTracker {
    pub fn new(metrics: Arc<tokio::sync::RwLock<TelemetryMetrics>>) -> Self {
        Self {
            frames_count: AtomicU64::new(0),
            bytes_count: AtomicU64::new(0),
            last_tick: std::sync::Mutex::new(Instant::now()),
            last_frames: AtomicU64::new(0),
            last_bytes: AtomicU64::new(0),
            metrics,
        }
    }

    /// Record a video frame transmitted through the pipeline
    pub fn record_frame(&self, byte_size: usize) {
        self.frames_count.fetch_add(1, Ordering::Relaxed);
        self.bytes_count.fetch_add(byte_size as u64, Ordering::Relaxed);
    }

    /// Update client connection metadata
    pub async fn on_client_connected(&self, name: String, os: String, conn_type: String, target_fps: u32, target_bitrate: u32) {
        let mut telem = self.metrics.write().await;
        telem.client_name = Some(name);
        telem.client_os = Some(os);
        telem.connection_type = conn_type;
        telem.is_streaming = true;
        telem.fps = target_fps as f32;
        telem.bitrate_kbps = target_bitrate;
    }

    /// Reset metadata when client disconnects
    pub async fn on_client_disconnected(&self) {
        let mut telem = self.metrics.write().await;
        telem.client_name = None;
        telem.client_os = None;
        telem.connection_type = "STANDBY".to_string();
        telem.is_streaming = false;
        telem.fps = 0.0;
        telem.bitrate_kbps = 0;
        telem.latency_ms = 0.0;
    }

    /// Updates streaming active status (e.g. when toggling Input-Only mode)
    pub async fn set_streaming(&self, streaming: bool) {
        let mut telem = self.metrics.write().await;
        telem.is_streaming = streaming;
        if !streaming {
            telem.fps = 0.0;
            telem.bitrate_kbps = 0;
        }
    }

    /// Update RTT latency from QUIC transport stats
    pub async fn update_latency(&self, rtt: Duration) {
        let rtt_ms = rtt.as_secs_f32() * 1000.0;
        let mut telem = self.metrics.write().await;
        telem.latency_ms = rtt_ms;
    }

    /// Calculate actual FPS and Bitrate based on elapsed time and atomic counters
    pub async fn tick(&self) {
        let now = Instant::now();
        let (elapsed, should_evaluate) = {
            let mut last_time = self.last_tick.lock().unwrap();
            let elapsed = now.duration_since(*last_time).as_secs_f32();
            if elapsed < 0.2 {
                (elapsed, false)
            } else {
                *last_time = now;
                (elapsed, true)
            }
        };

        if !should_evaluate {
            return;
        }

        let current_frames = self.frames_count.load(Ordering::Relaxed);
        let current_bytes = self.bytes_count.load(Ordering::Relaxed);
        let prev_frames = self.last_frames.swap(current_frames, Ordering::Relaxed);
        let prev_bytes = self.last_bytes.swap(current_bytes, Ordering::Relaxed);

        let delta_frames = current_frames.saturating_sub(prev_frames);
        let delta_bytes = current_bytes.saturating_sub(prev_bytes);

        let calc_fps = (delta_frames as f32) / elapsed;
        let calc_kbps = (((delta_bytes * 8) as f32) / 1000.0) / elapsed;

        let mut telem = self.metrics.write().await;
        if telem.is_streaming {
            if calc_fps > 0.0 {
                telem.fps = calc_fps;
            }
            if calc_kbps > 0.0 {
                telem.bitrate_kbps = calc_kbps as u32;
            }
        }
        telem.frames_sent = current_frames;
        telem.bytes_sent = current_bytes;
    }
}
