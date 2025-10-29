use clap::Parser;
use log::{error, info, warn};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::process;

/// Wake-on-LAN proxy that forwards magic packets between networks
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Network interface to listen on (e.g., eth0)
    #[arg(short = 'l', long)]
    listen_interface: String,

    /// Network interface to broadcast on (e.g., eth1)
    #[arg(short = 'b', long)]
    broadcast_interface: String,

    /// Port to listen on (default: 9)
    #[arg(short = 'p', long, default_value_t = 9)]
    port: u16,
}

const MAGIC_PACKET_SIZE: usize = 102;
const MAGIC_HEADER: [u8; 6] = [0xFF; 6];
const MAC_SIZE: usize = 6;

/// Parse and validate a Wake-on-LAN magic packet
fn parse_magic_packet(packet: &[u8]) -> Result<[u8; MAC_SIZE], String> {
    if packet.len() != MAGIC_PACKET_SIZE {
        return Err(format!(
            "Invalid packet size: {} (expected {})",
            packet.len(),
            MAGIC_PACKET_SIZE
        ));
    }

    // Verify magic header (6 bytes of 0xFF)
    if &packet[0..6] != MAGIC_HEADER {
        return Err("Invalid magic header".to_string());
    }

    // Extract target MAC address (first occurrence after header)
    let mut mac = [0u8; MAC_SIZE];
    mac.copy_from_slice(&packet[6..12]);

    // Verify MAC is repeated 16 times
    for i in 1..16 {
        let start = 6 + (i * MAC_SIZE);
        let end = start + MAC_SIZE;
        if &packet[start..end] != &mac {
            return Err("MAC address not repeated correctly".to_string());
        }
    }

    Ok(mac)
}

/// Format MAC address as string
fn format_mac(mac: &[u8; MAC_SIZE]) -> String {
    mac.iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(":")
}

/// Get the broadcast address for a network interface
fn get_broadcast_addr(interface: &str) -> Result<Ipv4Addr, String> {
    use std::process::Command;

    let output = Command::new("ip")
        .args(&["addr", "show", interface])
        .output()
        .map_err(|e| format!("Failed to execute ip command: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    // Parse broadcast address from output (only from inet lines, not link lines)
    for line in stdout.lines() {
        if line.contains("inet ") && !line.contains("inet6") && line.contains("brd") {
            if let Some(brd_pos) = line.find("brd") {
                let after_brd = &line[brd_pos + 4..];
                if let Some(addr_str) = after_brd.split_whitespace().next() {
                    return addr_str
                        .parse()
                        .map_err(|e| format!("Failed to parse broadcast address: {}", e));
                }
            }
        }
    }

    Err(format!(
        "Could not find broadcast address for interface {}",
        interface
    ))
}

/// Get the IP address for a network interface
fn get_interface_addr(interface: &str) -> Result<Ipv4Addr, String> {
    use std::process::Command;

    let output = Command::new("ip")
        .args(&["addr", "show", interface])
        .output()
        .map_err(|e| format!("Failed to execute ip command: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    // Parse inet address from output
    for line in stdout.lines() {
        if line.contains("inet ") && !line.contains("inet6") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let Some(pos) = parts.iter().position(|&x| x == "inet") {
                if let Some(addr_cidr) = parts.get(pos + 1) {
                    // Remove CIDR notation
                    let addr_str = addr_cidr.split('/').next().unwrap();
                    return addr_str
                        .parse()
                        .map_err(|e| format!("Failed to parse IP address: {}", e));
                }
            }
        }
    }

    Err(format!(
        "Could not find IP address for interface {}",
        interface
    ))
}

fn main() {
    env_logger::init();

    let args = Args::parse();

    info!("Starting WoL proxy");
    info!("Listen interface: {}", args.listen_interface);
    info!("Broadcast interface: {}", args.broadcast_interface);
    info!("Port: {}", args.port);

    // Get interface addresses
    let listen_addr = match get_interface_addr(&args.listen_interface) {
        Ok(addr) => addr,
        Err(e) => {
            error!("Failed to get listen interface address: {}", e);
            process::exit(1);
        }
    };

    let broadcast_addr = match get_broadcast_addr(&args.broadcast_interface) {
        Ok(addr) => addr,
        Err(e) => {
            error!("Failed to get broadcast address: {}", e);
            process::exit(1);
        }
    };

    info!("Listening on: {}:{}", listen_addr, args.port);
    info!("Broadcasting to: {}:{}", broadcast_addr, args.port);

    // Create listening socket
    let listen_socket = match Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to create listen socket: {}", e);
            process::exit(1);
        }
    };

    if let Err(e) = listen_socket.set_reuse_address(true) {
        error!("Failed to set SO_REUSEADDR: {}", e);
        process::exit(1);
    }

    let bind_addr = SocketAddr::new(IpAddr::V4(listen_addr), args.port);
    if let Err(e) = listen_socket.bind(&bind_addr.into()) {
        error!("Failed to bind to {}: {}", bind_addr, e);
        process::exit(1);
    }

    // Create broadcast socket
    let broadcast_socket = match Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to create broadcast socket: {}", e);
            process::exit(1);
        }
    };

    if let Err(e) = broadcast_socket.set_broadcast(true) {
        error!("Failed to set SO_BROADCAST: {}", e);
        process::exit(1);
    }

    info!("WoL proxy started successfully");

    let mut buf = [std::mem::MaybeUninit::<u8>::uninit(); 1024];

    loop {
        match listen_socket.recv_from(&mut buf) {
            Ok((size, source)) => {
                let source_addr = source.as_socket().map(|s| s.to_string()).unwrap_or_else(|| "unknown".to_string());

                info!("Received {} bytes from {}", size, source_addr);

                // Safety: recv_from initializes the first `size` bytes
                let received_data: Vec<u8> = buf[..size]
                    .iter()
                    .map(|b| unsafe { b.assume_init() })
                    .collect();

                // Parse magic packet
                match parse_magic_packet(&received_data) {
                    Ok(mac) => {
                        let mac_str = format_mac(&mac);
                        info!("Valid WoL packet for MAC: {}", mac_str);

                        // Forward to broadcast address
                        let dest = SocketAddr::new(IpAddr::V4(broadcast_addr), args.port);
                        match broadcast_socket.send_to(&received_data, &dest.into()) {
                            Ok(sent) => {
                                info!("Forwarded {} bytes to {} for MAC {}", sent, dest, mac_str);
                            }
                            Err(e) => {
                                error!("Failed to forward packet: {}", e);
                            }
                        }
                    }
                    Err(e) => {
                        warn!("Invalid magic packet from {}: {}", source_addr, e);
                    }
                }
            }
            Err(e) => {
                error!("Error receiving packet: {}", e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Create a valid magic packet for testing
    fn create_magic_packet(mac: [u8; 6]) -> Vec<u8> {
        let mut packet = Vec::with_capacity(MAGIC_PACKET_SIZE);
        // Add magic header (6 bytes of 0xFF)
        packet.extend_from_slice(&MAGIC_HEADER);
        // Add MAC address repeated 16 times
        for _ in 0..16 {
            packet.extend_from_slice(&mac);
        }
        packet
    }

    #[test]
    fn test_parse_valid_magic_packet() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let packet = create_magic_packet(mac);

        let result = parse_magic_packet(&packet);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), mac);
    }

    #[test]
    fn test_parse_invalid_size() {
        let packet = vec![0xFF; 50]; // Wrong size
        let result = parse_magic_packet(&packet);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Invalid packet size"));
    }

    #[test]
    fn test_parse_invalid_header() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let mut packet = create_magic_packet(mac);
        packet[0] = 0x00; // Corrupt the header

        let result = parse_magic_packet(&packet);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Invalid magic header"));
    }

    #[test]
    fn test_parse_invalid_mac_repetition() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let mut packet = create_magic_packet(mac);
        // Corrupt one of the MAC repetitions
        packet[50] = 0x11;

        let result = parse_magic_packet(&packet);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("MAC address not repeated correctly"));
    }

    #[test]
    fn test_format_mac() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let formatted = format_mac(&mac);
        assert_eq!(formatted, "AA:BB:CC:DD:EE:FF");
    }

    #[test]
    fn test_format_mac_all_zeros() {
        let mac = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let formatted = format_mac(&mac);
        assert_eq!(formatted, "00:00:00:00:00:00");
    }

    #[test]
    fn test_format_mac_all_ones() {
        let mac = [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        let formatted = format_mac(&mac);
        assert_eq!(formatted, "FF:FF:FF:FF:FF:FF");
    }

    #[test]
    fn test_magic_packet_size_constant() {
        // Verify the constant matches expected size
        assert_eq!(MAGIC_PACKET_SIZE, 6 + (16 * 6)); // header + (16 * MAC)
        assert_eq!(MAGIC_PACKET_SIZE, 102);
    }

    #[test]
    fn test_parse_multiple_different_macs() {
        let test_macs = vec![
            [0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
            [0xFF, 0xEE, 0xDD, 0xCC, 0xBB, 0xAA],
            [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC],
        ];

        for mac in test_macs {
            let packet = create_magic_packet(mac);
            let result = parse_magic_packet(&packet);
            assert!(result.is_ok());
            assert_eq!(result.unwrap(), mac);
        }
    }
}
