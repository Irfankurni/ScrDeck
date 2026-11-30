use scrdeck_core::protocol::{
    ButtonState, ClipboardPacket, DeviceRole, DisplayMode, HandshakeRequest, InputPacket,
    KeyModifiers, VideoCodec, PROTOCOL_VERSION,
};
use scrdeck_core::transport::{DualChannelConnection, QuicClient};
use scrdeck_host::pairing::generate_pairing_info;
use scrdeck_host::settings::HostSettings;
use std::time::Duration;

#[test]
fn test_pairing_info_generation() {
    let port = 7878;
    let host_name = "ScrDeck-TestHost";
    let pairing = generate_pairing_info(port, host_name);

    assert_eq!(pairing.port, 7878);
    assert!(!pairing.ip.is_empty());
    assert_eq!(pairing.pin.len(), 6);
    assert!(pairing.pin.chars().all(|c| c.is_ascii_digit()));
    assert!(pairing.uri.starts_with("scrdeck://connect?"));
    assert!(pairing.qr_svg.contains("<svg"));
    assert!(pairing.qr_svg.contains("</svg>"));
}

#[test]
fn test_default_settings_values() {
    let settings = HostSettings::default();
    assert_eq!(settings.fps, 60);
    assert_eq!(settings.bitrate_kbps, 15000);
    assert!(!settings.input_only);
    assert!(settings.clipboard_sync_enabled);
    assert!(settings.server_running);
}

#[tokio::test]
async fn test_host_server_headless_session() {
    let port = 17879;
    let device_name = "test-headless-host".to_string();

    let server = scrdeck_host::server::HostServer::new(
        port,
        device_name,
        Duration::from_millis(50),
    );
    let pin = server
        .active_pin_handle()
        .read()
        .await
        .clone()
        .expect("HostServer should initialize an active pairing PIN");

    let server_handle = tokio::spawn(async move {
        let _ = server.run().await;
    });

    tokio::time::sleep(Duration::from_millis(100)).await;

    let client = QuicClient::bind("127.0.0.1:0".parse().unwrap())
        .expect("Client failed to bind");
    let server_addr = format!("127.0.0.1:{port}").parse().unwrap();

    // 0. Unauthenticated handshake (missing/wrong PIN) must be rejected
    let bad_conn = client
        .connect(server_addr, "localhost")
        .await
        .expect("Failed to connect to HostServer");
    let (mut bad_hs_send, mut bad_hs_recv) = bad_conn.open_bi().await.unwrap();
    let bad_req = HandshakeRequest {
        version: PROTOCOL_VERSION,
        device_id: "unauth-client".to_string(),
        device_name: "Unauth Client".to_string(),
        role: DeviceRole::Client,
        supported_codecs: vec![VideoCodec::H264],
        screen_width: 1920,
        screen_height: 1080,
        scale_factor: 2.0,
        display_mode: DisplayMode::Extend,
        pairing_pin: None,
    };
    DualChannelConnection::send_handshake_request(&mut bad_hs_send, &bad_req)
        .await
        .unwrap();
    let bad_res = DualChannelConnection::recv_handshake_response(&mut bad_hs_recv)
        .await
        .unwrap();
    assert!(!bad_res.accepted);
    bad_conn.close(0, "rejected_unauth");

    let client_conn = client
        .connect(server_addr, "localhost")
        .await
        .expect("Failed to connect to HostServer");

    // 1. Authenticated Handshake with valid pairing PIN
    let (mut hs_send, mut hs_recv) = client_conn
        .open_bi()
        .await
        .expect("Failed to open handshake stream");

    let req = HandshakeRequest {
        version: PROTOCOL_VERSION,
        device_id: "test-client-tablet".to_string(),
        device_name: "Test Tablet".to_string(),
        role: DeviceRole::Client,
        supported_codecs: vec![VideoCodec::H264],
        screen_width: 1920,
        screen_height: 1080,
        scale_factor: 2.0,
        display_mode: DisplayMode::Extend,
        pairing_pin: Some(pin),
    };

    DualChannelConnection::send_handshake_request(&mut hs_send, &req)
        .await
        .expect("Failed sending handshake");

    let res = DualChannelConnection::recv_handshake_response(&mut hs_recv)
        .await
        .expect("Failed receiving handshake response");

    assert!(res.accepted);
    assert_eq!(res.session_id, "sess-test-client-tablet");

    // 2. Open Clipboard stream (Tablet -> Host)
    let (mut clip_send, mut clip_recv) = client_conn
        .open_bi()
        .await
        .expect("Failed to open clipboard stream");

    let clip_text = ClipboardPacket::SyncText {
        seq_id: 101,
        origin_device_id: "test-client-tablet".to_string(),
        text: "ScrDeck headless clipboard integration test".to_string(),
        timestamp_ms: 1718000000,
    };

    DualChannelConnection::send_clipboard(&mut clip_send, &clip_text)
        .await
        .expect("Failed to send SyncText");

    let ack = DualChannelConnection::recv_clipboard(&mut clip_recv)
        .await
        .expect("Failed to receive Clipboard Ack");

    assert_eq!(ack.seq_id(), 101);

    // 3. Open HID input stream (Tablet -> Host)
    let (mut hid_send, _hid_recv) = client_conn
        .open_bi()
        .await
        .expect("Failed to open HID stream");

    let input = InputPacket::MouseMove {
        x: 50.0,
        y: 80.0,
        is_relative: true,
    };
    DualChannelConnection::send_input(&mut hid_send, &input)
        .await
        .expect("Failed to send mouse move");

    let key = InputPacket::Keyboard {
        keycode: 32,
        scancode: 57,
        state: ButtonState::Pressed,
        modifiers: KeyModifiers::empty(),
    };
    DualChannelConnection::send_input(&mut hid_send, &key)
        .await
        .expect("Failed to send keypress");

    tokio::time::sleep(Duration::from_millis(50)).await;

    client_conn.close(0, "test_finished");
    server_handle.abort();
}
