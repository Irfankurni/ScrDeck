use scrdeck_core::clipboard::{
    compute_clipboard_hash, ClipboardBackend, ClipboardManager, MockClipboard,
};
use scrdeck_core::protocol::ClipboardPacket;

#[test]
fn test_clipboard_hash_consistency() {
    let text1 = "Hello ScrDeck";
    let text2 = "Hello ScrDeck";
    let text3 = "Different Text";

    assert_eq!(compute_clipboard_hash(text1), compute_clipboard_hash(text2));
    assert_ne!(compute_clipboard_hash(text1), compute_clipboard_hash(text3));
}

#[test]
fn test_clipboard_manager_local_change_detection() {
    let mock = MockClipboard::new();
    let mut manager = ClipboardManager::with_backend("host-1", mock);

    // Initial state: empty clipboard, no change detected
    assert!(manager.check_local_change().unwrap().is_none());

    // User copies text locally
    manager.backend_mut().set_text("First local copy").unwrap();
    let packet = manager.check_local_change().unwrap().expect("Should detect change");

    if let ClipboardPacket::SyncText { seq_id, origin_device_id, text, .. } = packet {
        assert_eq!(seq_id, 1);
        assert_eq!(origin_device_id, "host-1");
        assert_eq!(text, "First local copy");
    } else {
        panic!("Expected SyncText packet");
    }

    // Subsequent check without clipboard change MUST return None (no duplicate spam)
    assert!(manager.check_local_change().unwrap().is_none());

    // User copies new text locally
    manager.backend_mut().set_text("Second local copy").unwrap();
    let packet2 = manager.check_local_change().unwrap().expect("Should detect second change");
    if let ClipboardPacket::SyncText { seq_id, text, .. } = packet2 {
        assert_eq!(seq_id, 2);
        assert_eq!(text, "Second local copy");
    }
}

#[test]
fn test_clipboard_loop_prevention_on_remote_sync() {
    let mock = MockClipboard::new();
    let mut host_manager = ClipboardManager::with_backend("host-desktop", mock);

    // 1. Tablet copies text and sends it to Host
    let remote_packet = ClipboardPacket::SyncText {
        seq_id: 10,
        origin_device_id: "client-tablet".to_string(),
        text: "Copied from iPad".to_string(),
        timestamp_ms: 1718000000,
    };

    // Host receives remote packet
    let ack = host_manager
        .handle_remote_packet(&remote_packet)
        .unwrap()
        .expect("Host should acknowledge");

    assert_eq!(ack.seq_id(), 10);
    assert_eq!(ack.origin_device_id(), "host-desktop");

    // Verify host OS clipboard now has the text
    assert_eq!(
        host_manager.backend_mut().get_text().unwrap(),
        "Copied from iPad"
    );

    // CRITICAL LOOP-PREVENTION TEST:
    // Host's clipboard watcher checks the OS clipboard after writing remote text.
    // Because the hash matches the remote hash, it MUST NOT emit a new SyncText!
    let local_check = host_manager.check_local_change().unwrap();
    assert!(
        local_check.is_none(),
        "CRITICAL: Host re-broadcasted remote text! Loop prevention failed."
    );

    // Receiving the same remote packet again should be ignored
    let duplicate_ack = host_manager
        .handle_remote_packet(&remote_packet)
        .unwrap()
        .expect("Should still ack");
    assert_eq!(duplicate_ack.seq_id(), 10);
}

#[test]
fn test_clipboard_self_echo_prevention() {
    let mock = MockClipboard::new();
    let mut manager = ClipboardManager::with_backend("host-desktop", mock);

    // Packet with origin matching local device
    let self_packet = ClipboardPacket::SyncText {
        seq_id: 1,
        origin_device_id: "host-desktop".to_string(),
        text: "Echo packet".to_string(),
        timestamp_ms: 1718000000,
    };

    let result = manager.handle_remote_packet(&self_packet).unwrap();
    assert!(result.is_none(), "Self-echo packet must be discarded");
}
