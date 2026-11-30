 use crate::settings::HostSettings;
use crate::telemetry::TelemetryTracker;
use scrdeck_core::clipboard::{ArboardClipboard, ClipboardManager};
use scrdeck_core::input::{EnigoInputInjector, InputInjector};
use scrdeck_core::protocol::{
    DisplayMode, FrameType, HandshakeResponse, InputPacket, VideoChunkPacket, VideoCodec,
    PROTOCOL_VERSION,
};
use scrdeck_core::transport::DualChannelConnection;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock};

const MAX_PIN_FAILURES: u32 = 5;
const PIN_LOCKOUT_DURATION: Duration = Duration::from_secs(30);

/// Per-IP rate limiter for failed pairing PIN attempts.
#[derive(Default)]
pub struct AuthRateLimiter {
    attempts: HashMap<IpAddr, (u32, Option<Instant>)>,
}

impl AuthRateLimiter {
    fn is_locked_out(&mut self, ip: IpAddr) -> bool {
        if let Some((count, locked_until)) = self.attempts.get(&ip).copied() {
            if let Some(until) = locked_until {
                if Instant::now() < until {
                    return true;
                }
                self.attempts.insert(ip, (0, None));
                return false;
            }
            let _ = count;
        }
        false
    }

    fn record_failure(&mut self, ip: IpAddr) {
        let (count, _) = self.attempts.get(&ip).copied().unwrap_or((0, None));
        let next = count.saturating_add(1);
        let locked_until = if next >= MAX_PIN_FAILURES {
            Some(Instant::now() + PIN_LOCKOUT_DURATION)
        } else {
            None
        };
        self.attempts.insert(ip, (next, locked_until));
    }

    fn record_success(&mut self, ip: IpAddr) {
        self.attempts.remove(&ip);
    }
}

/// Handles an active client connection session
pub async fn handle_client_session(
    conn: DualChannelConnection,
    clipboard: Arc<Mutex<ClipboardManager<ArboardClipboard>>>,
    poll_interval: Duration,
    tracker: Arc<TelemetryTracker>,
    settings: Arc<RwLock<HostSettings>>,
    active_pin: Arc<RwLock<Option<String>>>,
    rate_limiter: Arc<Mutex<AuthRateLimiter>>,
) {
    let remote_addr = conn.remote_address();
    tracing::info!("Starting session for client at {remote_addr}");

    // 1. Initial Handshake over first reliable bi-directional stream
    let (mut hs_send, mut hs_recv) = match conn.accept_bi().await {
        Ok(streams) => streams,
        Err(e) => {
            tracing::error!("Failed accepting handshake stream from {remote_addr}: {e}");
            return;
        }
    };

    let req = match DualChannelConnection::recv_handshake_request(&mut hs_recv).await {
        Ok(req) => req,
        Err(e) => {
            tracing::error!("Failed reading handshake from {remote_addr}: {e}");
            return;
        }
    };

    if req.version != PROTOCOL_VERSION {
        let err_res = HandshakeResponse {
            accepted: false,
            session_id: String::new(),
            negotiated_codec: None,
            error_message: Some(format!(
                "Protocol version mismatch: client has {}, host requires {PROTOCOL_VERSION}",
                req.version
            )),
        };
        let _ = DualChannelConnection::send_handshake_response(&mut hs_send, &err_res).await;
        return;
    }

    // Verify pairing PIN and enforce per-IP rate limiting
    let peer_ip = remote_addr.ip();
    {
        let mut limiter = rate_limiter.lock().await;
        if limiter.is_locked_out(peer_ip) {
            tracing::warn!("Rejected locked-out peer {remote_addr}");
            let err_res = HandshakeResponse {
                accepted: false,
                session_id: String::new(),
                negotiated_codec: None,
                error_message: Some("Too many failed pairing attempts; try again later".to_string()),
            };
            let _ = DualChannelConnection::send_handshake_response(&mut hs_send, &err_res).await;
            return;
        }
    }

    let expected_pin = active_pin.read().await.clone();
    let pin_valid = match (&expected_pin, &req.pairing_pin) {
        (Some(expected), Some(provided)) => {
            scrdeck_core::transport::tls::constant_time_eq(expected.as_bytes(), provided.as_bytes())
        }
        (None, _) => false,
        (Some(_), None) => false,
    };

    if !pin_valid {
        {
            let mut limiter = rate_limiter.lock().await;
            limiter.record_failure(peer_ip);
        }
        tracing::warn!("Rejected unauthenticated handshake from {remote_addr} (invalid or missing PIN)");
        let err_res = HandshakeResponse {
            accepted: false,
            session_id: String::new(),
            negotiated_codec: None,
            error_message: Some("Authentication failed: invalid or missing pairing PIN".to_string()),
        };
        let _ = DualChannelConnection::send_handshake_response(&mut hs_send, &err_res).await;
        let _ = hs_send.finish();
        tokio::time::sleep(Duration::from_millis(50)).await;
        return;
    }

    {
        let mut limiter = rate_limiter.lock().await;
        limiter.record_success(peer_ip);
    }

    tracing::info!(
        "Handshake accepted from {} ({:?}) - Display: {}x{} @ scale {}, mode: {:?}",
        req.device_name,
        req.role,
        req.screen_width,
        req.screen_height,
        req.scale_factor,
        req.display_mode
    );

    // Sync initial display mode requested by the client unless host locked Input-Only mode
    let initial_settings = {
        let mut guard = settings.write().await;
        if !guard.input_only {
            guard.set_display_mode(req.display_mode);
        } else {
            tracing::info!("Host Input-Only lock active; ignoring client initial mode {:?}", req.display_mode);
        }
        guard.clone()
    };

    let session_id = format!("sess-{}", req.device_id);
    let chosen_codec = req
        .supported_codecs
        .first()
        .copied()
        .unwrap_or(VideoCodec::H264);

    let res = HandshakeResponse {
        accepted: true,
        session_id: session_id.clone(),
        negotiated_codec: Some(chosen_codec),
        error_message: None,
    };

    if let Err(e) = DualChannelConnection::send_handshake_response(&mut hs_send, &res).await {
        tracing::error!("Failed sending handshake response to {remote_addr}: {e}");
        return;
    }

    // Record client connection in live telemetry tracker
    let is_usb = remote_addr.ip().is_loopback();
    let conn_type = if is_usb {
        "USB 3.2 • 0-LAG".to_string()
    } else {
        "Wi-Fi 5GHz".to_string()
    };
    tracker
        .on_client_connected(
            req.device_name.clone(),
            format!("{:?}", req.role),
            conn_type,
            initial_settings.fps,
            initial_settings.bitrate_kbps,
        )
        .await;
    if initial_settings.display_mode == DisplayMode::InputOnly {
        tracker.set_streaming(false).await;
    }

    // Periodic telemetry updater (RTT latency from QUIC and live rates)
    let telem_handle = {
        let tracker = Arc::clone(&tracker);
        let conn = conn.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(500));
            loop {
                interval.tick().await;
                tracker.update_latency(conn.rtt()).await;
                tracker.tick().await;
            }
        })
    };

    // 2. Prepare OS input injector and clipboard synchronization
    let injector = Arc::new(Mutex::new(EnigoInputInjector::new()));

    // Dedicated Clipboard sync channel: open a bi-directional stream for clipboard
    let clipboard_stream = match conn.accept_bi().await {
        Ok(streams) => streams,
        Err(e) => {
            tracing::warn!("Client did not open dedicated clipboard stream: {e}");
            return;
        }
    };

    let (clip_send, clip_recv) = clipboard_stream;
    let clip_send = Arc::new(Mutex::new(clip_send));
    let clip_recv = Arc::new(Mutex::new(clip_recv));

    // Task 1: Incoming Clipboard sync from client (Tablet -> Host)
    let clip_recv_handle = {
        let clip_recv = Arc::clone(&clip_recv);
        let clip_send = Arc::clone(&clip_send);
        let clipboard = Arc::clone(&clipboard);
        let settings = Arc::clone(&settings);
        let device_name = req.device_name.clone();

        tokio::spawn(async move {
            loop {
                let mut recv_guard = clip_recv.lock().await;
                match DualChannelConnection::recv_clipboard(&mut *recv_guard).await {
                    Ok(packet) => {
                        drop(recv_guard);
                        if !settings.read().await.clipboard_sync_enabled {
                            continue;
                        }
                        let mut cb = clipboard.lock().await;
                        match cb.handle_remote_packet(&packet) {
                            Ok(Some(ack)) => {
                                let mut send_guard = clip_send.lock().await;
                                let _ =
                                    DualChannelConnection::send_clipboard(&mut *send_guard, &ack)
                                        .await;
                            }
                            Ok(None) => {}
                            Err(e) => tracing::warn!("Error handling clipboard packet: {e}"),
                        }
                    }
                    Err(e) => {
                        tracing::debug!("Clipboard receive stream closed for {device_name}: {e}");
                        break;
                    }
                }
            }
        })
    };

    // Task 2: Outgoing Clipboard sync from local OS changes (Host -> Tablet)
    let clip_watch_handle = {
        let clip_send = Arc::clone(&clip_send);
        let clipboard = Arc::clone(&clipboard);
        let settings = Arc::clone(&settings);
        let device_name = req.device_name.clone();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(poll_interval);
            loop {
                interval.tick().await;
                if !settings.read().await.clipboard_sync_enabled {
                    continue;
                }
                let maybe_packet = {
                    let mut cb = clipboard.lock().await;
                    cb.check_local_change().unwrap_or(None)
                };

                if let Some(packet) = maybe_packet {
                    let mut send_guard = clip_send.lock().await;
                    if let Err(e) =
                        DualChannelConnection::send_clipboard(&mut *send_guard, &packet).await
                    {
                        tracing::debug!("Failed sending clipboard update to {device_name}: {e}");
                        break;
                    }
                }
            }
        })
    };

    // Task 3: Accept incoming HID input streams (Keyboard, Touchpad, Mouse, DisplayMode)
    let hid_stream_handle = {
        let conn = conn.clone();
        let injector = Arc::clone(&injector);
        let settings = Arc::clone(&settings);
        let tracker = Arc::clone(&tracker);
        let device_name = req.device_name.clone();

        tokio::spawn(async move {
            loop {
                match conn.accept_bi().await {
                    Ok((_send, mut recv)) => {
                        let injector = Arc::clone(&injector);
                        let settings = Arc::clone(&settings);
                        let tracker = Arc::clone(&tracker);
                        tokio::spawn(async move {
                            loop {
                                match DualChannelConnection::recv_input(&mut recv).await {
                                    Ok(InputPacket::SetDisplayMode(mode)) => {
                                        let effective_mode = {
                                            let mut guard = settings.write().await;
                                            if guard.input_only && mode != DisplayMode::InputOnly {
                                                tracing::warn!("Blocked remote SetDisplayMode({mode:?}) while host Input-Only lock is active");
                                                guard.display_mode
                                            } else {
                                                tracing::info!("Client requested display mode: {mode:?}");
                                                guard.set_display_mode(mode);
                                                mode
                                            }
                                        };
                                        tracker
                                            .set_streaming(effective_mode != DisplayMode::InputOnly)
                                            .await;
                                    }
                                    Ok(packet) => {
                                        let mut inj = injector.lock().await;
                                        if let Err(e) = inj.handle_packet(&packet) {
                                            tracing::trace!("Error injecting input: {e}");
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                        });
                    }
                    Err(e) => {
                        tracing::debug!("Connection stream listener closed for {device_name}: {e}");
                        break;
                    }
                }
            }
        })
    };

    // Task 4: High-performance Video Streaming Datagram Channel (Host -> Tablet)
    let video_stream_handle = {
        let conn = conn.clone();
        let tracker = Arc::clone(&tracker);
        let settings = Arc::clone(&settings);
        let device_name = req.device_name.clone();
        let long_edge = req.screen_width.max(req.screen_height);
        let short_edge = req.screen_width.min(req.screen_height);
        let max_width = if long_edge >= 320 {
            (long_edge as usize).min(1920)
        } else {
            1920
        };
        let max_height = if short_edge >= 240 {
            (short_edge as usize).min(1080)
        } else {
            1080
        };

        tokio::task::spawn_blocking(move || {
            let mut active_fps = initial_settings.fps.clamp(1, 120);
            let mut active_bitrate = initial_settings.bitrate_kbps.clamp(500, 50_000);
            let mut active_mode = initial_settings.display_mode;

            let max_chunk_payload = conn
                .inner()
                .max_datagram_size()
                .map(|m| m.saturating_sub(64).clamp(512, 1100))
                .unwrap_or(1100);

            let mut streamer: Option<crate::capture::ScreenStreamer> =
                if active_mode == DisplayMode::InputOnly {
                    tracing::info!(
                        "Session started in Input-Only mode for {device_name} (video capture/encoder paused)"
                    );
                    None
                } else {
                    match crate::capture::ScreenStreamer::new(
                        max_width,
                        max_height,
                        active_fps,
                        active_bitrate,
                        active_mode == DisplayMode::Extend,
                    ) {
                        Ok(s) => {
                            tracing::info!(
                                "Streaming initialized for {device_name}: {}x{} @ {active_fps} FPS ({active_bitrate} kbps, mode={active_mode:?}, encoder={}, max_chunk={max_chunk_payload}B)",
                                s.width(),
                                s.height(),
                                s.encoder_name()
                            );
                            Some(s)
                        }
                        Err(e) => {
                            tracing::error!("Failed to start ScreenStreamer: {e}");
                            return;
                        }
                    }
                };

            let stream_start = Instant::now();
            let mut tick_id = 0u64;
            let mut frame_id = 0u64;
            let mut encoded_frames_sent = 0u64;
            let mut next_tick = Instant::now() + Duration::from_micros(1_000_000 / active_fps as u64);

            loop {
                if conn.inner().close_reason().is_some() {
                    break;
                }

                // Periodically sync HostSettings without blocking the video thread
                if tick_id % 10 == 0 {
                    if let Ok(guard) = settings.try_read() {
                        let next_mode = if guard.input_only {
                            DisplayMode::InputOnly
                        } else {
                            guard.display_mode
                        };
                        let next_fps = guard.fps.clamp(1, 120);
                        let next_bitrate = guard.bitrate_kbps.clamp(500, 50_000);

                        if next_mode != active_mode {
                            tracing::info!("Display pipeline mode changed: {active_mode:?} -> {next_mode:?}");
                            if next_mode == DisplayMode::InputOnly {
                                // Drop streamer so capture & GPU/CPU encoder use 0% resources
                                streamer = None;
                            } else {
                                let needs_recreate = streamer.is_none()
                                    || (active_mode == DisplayMode::Extend)
                                        != (next_mode == DisplayMode::Extend);
                                if needs_recreate {
                                    streamer = None;
                                    match crate::capture::ScreenStreamer::new(
                                        max_width,
                                        max_height,
                                        next_fps,
                                        next_bitrate,
                                        next_mode == DisplayMode::Extend,
                                    ) {
                                        Ok(s) => {
                                            tracing::info!(
                                                "Re-initialized video pipeline: {}x{} (mode={next_mode:?}, encoder={})",
                                                s.width(),
                                                s.height(),
                                                s.encoder_name()
                                            );
                                            streamer = Some(s);
                                            encoded_frames_sent = 0;
                                            // Leave a 1-ID gap so client detects encoder reset and flushes stale DPB
                                            frame_id += 1;
                                        }
                                        Err(e) => {
                                            tracing::error!("Failed switching display pipeline: {e}");
                                        }
                                    }
                                }
                            }
                            active_mode = next_mode;
                            active_fps = next_fps;
                            active_bitrate = next_bitrate;
                            next_tick = Instant::now() + Duration::from_micros(1_000_000 / active_fps as u64);
                        } else if next_fps != active_fps || next_bitrate != active_bitrate {
                            if let Some(ref mut s) = streamer {
                                if let Err(e) = s.reconfigure(next_fps, next_bitrate) {
                                    tracing::warn!("Failed reconfiguring encoder: {e}");
                                } else {
                                    active_fps = next_fps;
                                    active_bitrate = next_bitrate;
                                    next_tick = Instant::now() + Duration::from_micros(1_000_000 / active_fps as u64);
                                }
                            } else {
                                active_fps = next_fps;
                                active_bitrate = next_bitrate;
                            }
                        }
                    }
                }

                let Some(ref mut active_streamer) = streamer else {
                    std::thread::sleep(Duration::from_millis(50));
                    tick_id += 1;
                    next_tick = Instant::now() + Duration::from_micros(1_000_000 / active_fps as u64);
                    continue;
                };

                let frame_interval = Duration::from_micros(1_000_000 / active_fps as u64);
                tick_id += 1;

                // Force keyframe on initial encoded frames and every 2 seconds
                let force_keyframe =
                    encoded_frames_sent < 3 || tick_id % (active_fps as u64 * 2) == 0;
                let elapsed_stream = stream_start.elapsed();
                let pts_us = elapsed_stream.as_micros() as u64;
                let ts_ms = elapsed_stream.as_millis() as u64;
                let width = active_streamer.width();
                let height = active_streamer.height();

                match active_streamer.capture_and_encode(force_keyframe, ts_ms) {
                    Ok(encoded) => {
                        if !encoded.data.is_empty() {
                            if encoded_frames_sent == 0 && !encoded.is_keyframe {
                                tracing::debug!("Waiting for initial keyframe after pipeline init");
                                continue;
                            }
                            frame_id += 1;
                            let byte_size = encoded.data.len();
                            let frame_type = if encoded.is_keyframe {
                                FrameType::KeyFrame
                            } else {
                                FrameType::DeltaFrame
                            };

                            let chunks = VideoChunkPacket::split_frame(
                                frame_id,
                                pts_us,
                                chosen_codec,
                                frame_type,
                                width,
                                height,
                                encoded.data,
                                max_chunk_payload,
                            );

                            let total_chunks = chunks.len();
                            let mut send_failed = false;
                            for (idx, chunk) in chunks.into_iter().enumerate() {
                                if let Err(e) = conn.send_video_chunk(&chunk) {
                                    tracing::trace!("Datagram send chunk error: {e}");
                                    send_failed = true;
                                }
                                // Pace large IDR keyframe bursts so zero chunks drop across mode switches
                                if frame_type == FrameType::KeyFrame
                                    && total_chunks > 8
                                    && (idx + 1) % 4 == 0
                                {
                                    std::thread::sleep(Duration::from_micros(300));
                                } else if total_chunks > 16 && (idx + 1) % 16 == 0 {
                                    std::thread::sleep(Duration::from_micros(80));
                                }
                            }

                            if send_failed && conn.rtt().is_zero() {
                                break;
                            }

                            encoded_frames_sent += 1;
                            tracker.record_frame(byte_size);

                            if frame_id % (active_fps as u64 * 5) == 1 {
                                tracing::info!(
                                    "Live desktop streaming active ({}): sent {frame_id} frames ({} KB/frame, {total_chunks} chunks) to {device_name}",
                                    active_streamer.encoder_name(),
                                    byte_size / 1024
                                );
                            }
                        }
                    }
                    Err(e) => {
                        tracing::debug!("Capture tick skipped: {e}");
                    }
                }

                // Fixed-deadline pacing prevents 1-2ms jitter from drifting below target FPS
                let now = Instant::now();
                if now < next_tick {
                    std::thread::sleep(next_tick - now);
                    next_tick += frame_interval;
                } else if now.duration_since(next_tick) > frame_interval * 3 {
                    next_tick = now + frame_interval;
                } else {
                    next_tick += frame_interval;
                }
            }
        })
    };

    // Wait until connection closes
    let _ = tokio::join!(
        clip_recv_handle,
        clip_watch_handle,
        hid_stream_handle,
        video_stream_handle
    );
    telem_handle.abort();
    tracker.on_client_disconnected().await;
    tracing::info!("Session ended for client {}", req.device_name);
}
