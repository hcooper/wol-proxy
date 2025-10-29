use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;

const MAGIC_PACKET_SIZE: usize = 102;

/// Create a valid WoL magic packet
fn create_magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(MAGIC_PACKET_SIZE);
    // Add magic header (6 bytes of 0xFF)
    packet.extend_from_slice(&[0xFF; 6]);
    // Add MAC address repeated 16 times
    for _ in 0..16 {
        packet.extend_from_slice(&mac);
    }
    packet
}

#[test]
fn test_magic_packet_construction() {
    let mac = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC];
    let packet = create_magic_packet(mac);

    // Verify packet size
    assert_eq!(packet.len(), MAGIC_PACKET_SIZE);

    // Verify magic header
    assert_eq!(&packet[0..6], &[0xFF; 6]);

    // Verify MAC repetitions
    for i in 0..16 {
        let start = 6 + (i * 6);
        let end = start + 6;
        assert_eq!(&packet[start..end], &mac);
    }
}

#[test]
fn test_udp_socket_send_magic_packet() {
    // This test verifies we can create and send a magic packet over UDP
    let socket = UdpSocket::bind("127.0.0.1:0").expect("Failed to bind socket");
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .expect("Failed to set timeout");

    let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
    let packet = create_magic_packet(mac);

    // Try to send to localhost (this won't actually wake anything, just tests sending)
    let target = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 9);

    // We don't expect this to succeed (no listener), but it should not panic
    let _ = socket.send_to(&packet, target);
}

#[test]
fn test_magic_packet_broadcast_format() {
    // Test that broadcast-destined packets maintain correct format
    let mac = [0x01, 0x23, 0x45, 0x67, 0x89, 0xAB];
    let packet = create_magic_packet(mac);

    // Simulate what would be sent over network
    let mut buffer = vec![0u8; 1024];
    buffer[..packet.len()].copy_from_slice(&packet);

    // Verify received packet structure
    assert_eq!(buffer[..6], [0xFF; 6]);

    let received_mac = &buffer[6..12];
    assert_eq!(received_mac, mac);
}

#[test]
fn test_multiple_mac_addresses() {
    let test_cases = vec![
        [0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
        [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF],
        [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC],
        [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        [0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];

    for mac in test_cases {
        let packet = create_magic_packet(mac);
        assert_eq!(packet.len(), MAGIC_PACKET_SIZE);

        // Verify all 16 MAC repetitions
        for i in 0..16 {
            let start = 6 + (i * 6);
            assert_eq!(&packet[start..start + 6], &mac);
        }
    }
}

#[test]
fn test_packet_size_constant() {
    // Verify the magic packet size constant
    let expected_size = 6 + (16 * 6); // header + (16 * MAC)
    assert_eq!(MAGIC_PACKET_SIZE, expected_size);
    assert_eq!(MAGIC_PACKET_SIZE, 102);
}
