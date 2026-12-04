use scrdeck_core::protocol::{
    deserialize_packet, serialize_packet, ButtonState, ClipboardPacket, DeviceRole, DisplayMode,
    FrameType, HandshakeRequest, HandshakeResponse, InputPacket, KeyModifiers, MouseButton,
    SwipeDirection, TouchPhase, TouchpadGesture, VideoChunkPacket, VideoCodec, VideoFrameAssembler,
    PROTOCOL_VERSION,
};

#[test]
fn test_video_chunk_packet_serialization() {
    let packet = VideoChunkPacket {
        frame_id: 1042,
        timestamp_us: 1718000000123456,
        codec: VideoCodec::H265,
        frame_type: FrameType::KeyFrame,
        chunk_index: 0,
        total_chunks: 5,
        width: 2560,
        height: 1600,
        data: vec![0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0x00, 0x28],
    };

    let encoded = serialize_packet(&packet).expect("Serialization failed");
    let decoded: VideoChunkPacket = deserialize_packet(&encoded).expect("Deserialization failed");

    assert_eq!(packet, decoded);
}

#[test]
fn test_video_chunk_split_and_assembly() {
    let frame_id = 99;
    let timestamp_us = 123456789;
    let codec = VideoCodec::H264;
    let frame_type = FrameType::KeyFrame;
    let width = 1920;
    let height = 1080;

    // Simulate 5000 bytes payload
    let raw_payload: Vec<u8> = (0..5000).map(|i| (i % 256) as u8).collect();
    let max_chunk_size = 1200;

    let chunks = VideoChunkPacket::split_frame(
        frame_id,
        timestamp_us,
        codec,
        frame_type,
        width,
        height,
        &raw_payload,
        max_chunk_size,
    );

    assert_eq!(chunks.len(), 5); // 1200 * 4 = 4800, + 200 = 5000

    let mut assembler = VideoFrameAssembler::new();
    let mut assembled = None;

    // Feed chunks (even out of order: chunk 1, 0, 3, 2, 4)
    let reordered_indices = [1, 0, 3, 2, 4];
    for &idx in &reordered_indices {
        let chunk = chunks[idx].clone();
        if let Some(frame) = assembler.push_chunk(chunk) {
            assembled = Some(frame);
        }
    }

    let frame = assembled.expect("Frame should be fully reassembled");
    assert_eq!(frame.frame_id, frame_id);
    assert_eq!(frame.timestamp_us, timestamp_us);
    assert_eq!(frame.codec, codec);
    assert_eq!(frame.frame_type, frame_type);
    assert_eq!(frame.width, width);
    assert_eq!(frame.height, height);
    assert_eq!(frame.data, raw_payload);
}

#[test]
fn test_input_packet_serialization() {
    let packets = vec![
        InputPacket::MouseMove {
            x: 540.5,
            y: 960.0,
            is_relative: false,
        },
        InputPacket::MouseButton {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
        },
        InputPacket::MouseScroll {
            delta_x: 0.0,
            delta_y: -12.5,
            is_precise: true,
        },
        InputPacket::Touch {
            touch_id: 1,
            x: 0.45,
            y: 0.82,
            phase: TouchPhase::Down,
            pressure: Some(0.85),
            tilt_x: Some(15.0),
            tilt_y: Some(-5.0),
        },
        InputPacket::Keyboard {
            keycode: 65,
            scancode: 30,
            state: ButtonState::Pressed,
            modifiers: KeyModifiers {
                shift: true,
                ctrl: false,
                alt: false,
                meta: false,
            },
        },
        InputPacket::Gesture(TouchpadGesture::PinchZoom { scale: 1.25 }),
        InputPacket::Gesture(TouchpadGesture::TwoFingerSwipe { dx: 10.0, dy: -5.0 }),
        InputPacket::Gesture(TouchpadGesture::MultiFingerSwipe {
            fingers: 3,
            direction: SwipeDirection::Up,
        }),
        InputPacket::SetDisplayMode(DisplayMode::Mirror),
        InputPacket::SetDisplayMode(DisplayMode::InputOnly),
    ];

    for packet in packets {
        let encoded = serialize_packet(&packet).expect("InputPacket serialization failed");
        let decoded: InputPacket =
            deserialize_packet(&encoded).expect("InputPacket deserialization failed");
        assert_eq!(packet, decoded);
    }
}

#[test]
fn test_clipboard_packet_serialization_and_anti_echo() {
    let local_device = "host-laptop-linux";
    let remote_device = "client-tablet-android";

    let text_packet = ClipboardPacket::SyncText {
        seq_id: 1,
        origin_device_id: remote_device.to_string(),
        text: "https://github.com/scrdeck/scrdeck".to_string(),
        timestamp_ms: 1718000000,
    };

    let encoded_text = serialize_packet(&text_packet).expect("SyncText serialization failed");
    let decoded_text: ClipboardPacket =
        deserialize_packet(&encoded_text).expect("SyncText deserialization failed");

    assert_eq!(text_packet, decoded_text);
    assert_eq!(decoded_text.seq_id(), 1);
    assert_eq!(decoded_text.origin_device_id(), remote_device);
    assert!(!decoded_text.is_echo(local_device));
    assert!(decoded_text.is_echo(remote_device));

    // Test image packet
    let image_packet = ClipboardPacket::SyncImage {
        seq_id: 2,
        origin_device_id: local_device.to_string(),
        mime_type: "image/png".to_string(),
        data: vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        timestamp_ms: 1718000010,
    };

    let encoded_img = serialize_packet(&image_packet).expect("SyncImage serialization failed");
    let decoded_img: ClipboardPacket =
        deserialize_packet(&encoded_img).expect("SyncImage deserialization failed");

    assert_eq!(image_packet, decoded_img);
    assert!(decoded_img.is_echo(local_device));
}

#[test]
fn test_handshake_serialization() {
    let req = HandshakeRequest {
        version: PROTOCOL_VERSION,
        device_id: "client-ipad-pro".to_string(),
        device_name: "Irfan's iPad Pro".to_string(),
        role: DeviceRole::Client,
        supported_codecs: vec![VideoCodec::H265, VideoCodec::H264],
        screen_width: 2732,
        screen_height: 2048,
        scale_factor: 2.0,
        display_mode: DisplayMode::Extend,
        pairing_pin: Some("123456".to_string()),
    };

    let encoded_req = serialize_packet(&req).expect("HandshakeRequest serialization failed");
    let decoded_req: HandshakeRequest =
        deserialize_packet(&encoded_req).expect("HandshakeRequest deserialization failed");
    assert_eq!(req, decoded_req);

    let res = HandshakeResponse {
        accepted: true,
        session_id: "sess-abc-123".to_string(),
        negotiated_codec: Some(VideoCodec::H265),
        error_message: None,
    };

    let encoded_res = serialize_packet(&res).expect("HandshakeResponse serialization failed");
    let decoded_res: HandshakeResponse =
        deserialize_packet(&encoded_res).expect("HandshakeResponse deserialization failed");
    assert_eq!(res, decoded_res);
}

#[test]
fn test_corrupted_payload_handling() {
    let corrupt_bytes = vec![0xFF, 0xFE, 0xFD];
    let result: scrdeck_core::Result<InputPacket> = deserialize_packet(&corrupt_bytes);
    assert!(result.is_err());
}
