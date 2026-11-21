use scrdeck_core::discovery::{HostBroadcaster, SCRDECK_SERVICE_TYPE};

#[test]
fn test_service_type_format() {
    assert_eq!(SCRDECK_SERVICE_TYPE, "_scrdeck._udp.local.");
}

#[test]
fn test_host_broadcaster_lifecycle() {
    // Test creating and stopping an mDNS broadcaster instance
    let broadcaster = HostBroadcaster::start(
        "test-host-instance",
        55555,
        "Test PC",
        "linux",
    );

    // If local network multicast socket is permitted, verify it starts and stops cleanly
    if let Ok(b) = broadcaster {
        assert!(b.stop().is_ok());
    }
}
