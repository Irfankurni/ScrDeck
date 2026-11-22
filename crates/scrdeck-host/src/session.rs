use crate::telemetry::TelemetryTracker;
use scrdeck_core::clipboard::{ArboardClipboard, ClipboardManager};
use scrdeck_core::input::{EnigoInputInjector, InputInjector};
use scrdeck_core::protocol::{
    FrameType, HandshakeResponse, VideoChunkPacket, VideoCodec, PROTOCOL_VERSION,
};
use scrdeck_core::transport::DualChannelConnection;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

/// Handles an active client connection session
pub async fn handle_client_session(
    conn: DualChannelConnection,
    clipboard: Arc<Mutex<ClipboardManager<ArboardClipboard>>>,
    poll_interval: Duration,
    tracker: Arc<TelemetryTracker>,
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

    tracing::info!(
        "Handshake accepted from {} ({:?}) - Display: {}x{} @ scale {}",
        req.device_name,
        req.role,
        req.screen_width,
        req.screen_height,
        req.scale_factor
    );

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
            60,
            15_000,
        )
        .await;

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
        let device_name = req.device_name.clone();

        tokio::spawn(async move {
            loop {
                let mut recv_guard = clip_recv.lock().await;
                match DualChannelConnection::recv_clipboard(&mut *recv_guard).await {
                    Ok(packet) => {
                        drop(recv_guard);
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
        let device_name = req.device_name.clone();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(poll_interval);
            loop {
                interval.tick().await;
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

    // Task 3: Accept incoming HID input streams (Keyboard, Touchpad, Mouse)
    let hid_stream_handle = {
        let conn = conn.clone();
        let injector = Arc::clone(&injector);
        let device_name = req.device_name.clone();

        tokio::spawn(async move {
            loop {
                match conn.accept_bi().await {
                    Ok((_send, mut recv)) => {
                        let injector = Arc::clone(&injector);
                        tokio::spawn(async move {
                            loop {
                                match DualChannelConnection::recv_input(&mut recv).await {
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
        let device_name = req.device_name.clone();
        let width = 1920u32;
        let height = 1080u32;
        let target_fps = 60u64;

        tokio::task::spawn_blocking(move || {
            let mut streamer =
                match crate::capture::ScreenStreamer::new(width as usize, height as usize) {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::error!("Failed to start ScreenStreamer: {e}");
                        return;
                    }
                };

            let frame_interval = Duration::from_micros(1_000_000 / target_fps);
            let mut frame_id = 0u64;

            loop {
                let loop_start = std::time::Instant::now();
                frame_id += 1;

                // Force keyframe on initial frames and every 2 seconds
                let force_keyframe = frame_id <= 3 || frame_id % (target_fps * 2) == 0;
                let pts_us = frame_id * (1_000_000 / target_fps);

                match streamer.capture_and_encode(force_keyframe) {
                    Ok(encoded) => {
                        if !encoded.data.is_empty() {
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
                                &encoded.data,
                                1100,
                            );

                            let mut send_failed = false;
                            for chunk in chunks {
                                if let Err(e) = conn.send_video_chunk(&chunk) {
                                    tracing::trace!("Datagram send chunk error: {e}");
                                    send_failed = true;
                                }
                            }

                            if send_failed && conn.rtt().is_zero() {
                                break;
                            }

                            tracker.record_frame(byte_size);

                            if frame_id % (target_fps * 5) == 1 {
                                tracing::info!(
                                    "Live desktop streaming active: sent {frame_id} frames ({} KB/frame) to {device_name}",
                                    byte_size / 1024
                                );
                            }
                        }
                    }
                    Err(e) => {
                        tracing::debug!("Capture tick skipped: {e}");
                    }
                }

                let elapsed = loop_start.elapsed();
                if elapsed < frame_interval {
                    std::thread::sleep(frame_interval - elapsed);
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
