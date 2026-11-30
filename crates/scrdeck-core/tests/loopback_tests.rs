use scrdeck_core::protocol::{
    ButtonState, ClipboardPacket, DeviceRole, DisplayMode, FrameType, HandshakeRequest,
    HandshakeResponse, InputPacket, KeyModifiers, MouseButton, VideoChunkPacket, VideoCodec,
    VideoFrameAssembler, PROTOCOL_VERSION,
};
use scrdeck_core::transport::{DualChannelConnection, QuicClient, QuicServer};
use std::time::Duration;
use tokio::sync::oneshot;

#[tokio::test]
async fn test_quic_dual_channel_loopback() {
    // 1. Bind Server on dynamic loopback port
    let server = QuicServer::bind("127.0.0.1:0".parse().unwrap())
        .expect("Failed to bind QuicServer");
    let server_addr = server.local_addr().expect("Failed to get local addr");

    // 2. Bind Client
    let client = QuicClient::bind("127.0.0.1:0".parse().unwrap())
        .expect("Failed to bind QuicClient");

    let (done_tx, done_rx) = oneshot::channel();

    // 3. Spawn Server Task
    let server_task = tokio::spawn(async move {
        let server_conn = server.accept().await.expect("Server failed to accept connection");

        // --- Step A: Handshake over Reliable Stream ---
        let (mut hs_send, mut hs_recv) = server_conn
            .accept_bi()
            .await
            .expect("Server failed to accept handshake stream");
        let req = DualChannelConnection::recv_handshake_request(&mut hs_recv)
            .await
            .expect("Server failed to receive HandshakeRequest");

        assert_eq!(req.version, PROTOCOL_VERSION);
        assert_eq!(req.device_id, "test-client-tablet");

        let res = HandshakeResponse {
            accepted: true,
            session_id: "sess-loopback-001".to_string(),
            negotiated_codec: Some(VideoCodec::H264),
            error_message: None,
        };
        DualChannelConnection::send_handshake_response(&mut hs_send, &res)
            .await
            .expect("Server failed to send HandshakeResponse");

        // --- Step B: Reliable Stream for HID Input ---
        let (_hid_send, mut hid_recv) = server_conn
            .accept_bi()
            .await
            .expect("Server failed to accept HID stream");

        let mut received_inputs = Vec::new();
        for _ in 0..3 {
            let input = DualChannelConnection::recv_input(&mut hid_recv)
                .await
                .expect("Server failed to receive InputPacket");
            received_inputs.push(input);
        }

        // --- Step C: Reliable Stream for Universal Clipboard ---
        let (mut clip_send, mut clip_recv) = server_conn
            .accept_bi()
            .await
            .expect("Server failed to accept Clipboard stream");

        let clip_packet = DualChannelConnection::recv_clipboard(&mut clip_recv)
            .await
            .expect("Server failed to receive ClipboardPacket");

        if let ClipboardPacket::SyncText { seq_id, origin_device_id, .. } = clip_packet {
            let ack = ClipboardPacket::Ack {
                seq_id,
                origin_device_id: "host-desktop".to_string(),
            };
            DualChannelConnection::send_clipboard(&mut clip_send, &ack)
                .await
                .expect("Server failed to send Clipboard Ack");

            assert_eq!(origin_device_id, "test-client-tablet");
        } else {
            panic!("Expected SyncText packet");
        }

        // --- Step D: Unreliable Datagrams for Video Streaming ---
        let video_payload = vec![0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC];
        let chunk = VideoChunkPacket {
            frame_id: 1,
            timestamp_us: 1000000,
            codec: VideoCodec::H264,
            frame_type: FrameType::KeyFrame,
            chunk_index: 0,
            total_chunks: 1,
            width: 1920,
            height: 1080,
            data: video_payload,
        };

        // Send datagram periodically until client signals completion
        let send_handle = {
            let server_conn = server_conn.clone();
            let chunk = chunk.clone();
            tokio::spawn(async move {
                for _ in 0..10 {
                    let _ = server_conn.send_video_chunk(&chunk);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
        };

        // Wait for client to confirm datagram reception
        let _ = done_rx.await;
        send_handle.abort();

        received_inputs
    });

    // 4. Client Task execution
    let client_conn = client
        .connect(server_addr, "localhost")
        .await
        .expect("Client failed to connect to QuicServer");

    // --- Step A: Client Handshake ---
    let (mut hs_send, mut hs_recv) = client_conn
        .open_bi()
        .await
        .expect("Client failed to open handshake stream");

    let req = HandshakeRequest {
        version: PROTOCOL_VERSION,
        device_id: "test-client-tablet".to_string(),
        device_name: "Tablet Client".to_string(),
        role: DeviceRole::Client,
        supported_codecs: vec![VideoCodec::H264],
        screen_width: 1920,
        screen_height: 1080,
        scale_factor: 2.0,
        display_mode: DisplayMode::Extend,
        pairing_pin: None,
    };

    DualChannelConnection::send_handshake_request(&mut hs_send, &req)
        .await
        .expect("Client failed to send HandshakeRequest");

    let res = DualChannelConnection::recv_handshake_response(&mut hs_recv)
        .await
        .expect("Client failed to receive HandshakeResponse");

    assert!(res.accepted);
    assert_eq!(res.session_id, "sess-loopback-001");
    assert_eq!(res.negotiated_codec, Some(VideoCodec::H264));

    // --- Step B: Client sends HID Input over Reliable Stream ---
    let (mut hid_send, _hid_recv) = client_conn
        .open_bi()
        .await
        .expect("Client failed to open HID stream");

    let sent_inputs = vec![
        InputPacket::MouseMove {
            x: 100.0,
            y: 200.0,
            is_relative: false,
        },
        InputPacket::MouseButton {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
        },
        InputPacket::Keyboard {
            keycode: 42,
            scancode: 16,
            state: ButtonState::Pressed,
            modifiers: KeyModifiers {
                shift: true,
                ctrl: false,
                alt: false,
                meta: false,
            },
        },
    ];

    for input in &sent_inputs {
        DualChannelConnection::send_input(&mut hid_send, input)
            .await
            .expect("Client failed to send InputPacket");
    }

    // --- Step C: Client sends Clipboard sync over Reliable Stream ---
    let (mut clip_send, mut clip_recv) = client_conn
        .open_bi()
        .await
        .expect("Client failed to open Clipboard stream");

    let clip_text = ClipboardPacket::SyncText {
        seq_id: 42,
        origin_device_id: "test-client-tablet".to_string(),
        text: "ScrDeck copy paste test content".to_string(),
        timestamp_ms: 1718000000,
    };

    DualChannelConnection::send_clipboard(&mut clip_send, &clip_text)
        .await
        .expect("Client failed to send SyncText");

    let ack = DualChannelConnection::recv_clipboard(&mut clip_recv)
        .await
        .expect("Client failed to receive Ack");

    assert_eq!(ack.seq_id(), 42);
    assert_eq!(ack.origin_device_id(), "host-desktop");

    // --- Step D: Client receives Video chunk over Unreliable Datagram Channel ---
    let received_chunk = client_conn
        .recv_video_chunk()
        .await
        .expect("Client failed to receive video datagram");

    assert_eq!(received_chunk.frame_id, 1);
    assert_eq!(received_chunk.width, 1920);
    assert_eq!(received_chunk.height, 1080);
    assert_eq!(received_chunk.data, vec![0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC]);

    let mut assembler = VideoFrameAssembler::new();
    let frame = assembler
        .push_chunk(received_chunk)
        .expect("Should assemble full frame");
    assert_eq!(frame.frame_id, 1);
    assert_eq!(frame.data, vec![0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC]);

    // Signal server task that datagram was received and test is done
    let _ = done_tx.send(());

    // Verify server task finished successfully and received all HID inputs
    let received_inputs = server_task.await.expect("Server task panicked");
    assert_eq!(received_inputs, sent_inputs);
}

#[tokio::test]
async fn test_quic_tls_fingerprint_pinning() {
    let server = QuicServer::bind("127.0.0.1:0".parse().unwrap())
        .expect("Failed to bind QuicServer");
    let server_addr = server.local_addr().unwrap();
    let real_fp = server.cert_fingerprint().to_string();
    assert_eq!(real_fp.len(), 64);

    let accept_task = tokio::spawn(async move {
        loop {
            if server.accept().await.is_err() {
                break;
            }
        }
    });

    // Matching fingerprint must succeed
    let good_client = QuicClient::bind_with_fingerprint(
        "127.0.0.1:0".parse().unwrap(),
        Some(real_fp),
    )
    .expect("Failed to bind good_client");
    let conn = good_client
        .connect(server_addr, "localhost")
        .await
        .expect("Matching fingerprint should connect");
    conn.close(0, "pin_ok");

    // Mismatched fingerprint must fail TLS verification
    let bad_client = QuicClient::bind_with_fingerprint(
        "127.0.0.1:0".parse().unwrap(),
        Some("0".repeat(64)),
    )
    .expect("Failed to bind bad_client");
    assert!(bad_client.connect(server_addr, "localhost").await.is_err());

    accept_task.abort();
}
