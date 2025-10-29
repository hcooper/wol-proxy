# WoL Proxy

A Wake-on-LAN proxy written in Rust that forwards magic packets between two networks.

## Overview

This proxy runs on a server that bridges two networks, listening for WoL magic packets on one network interface and broadcasting them to another network interface.

## Building

```bash
cargo build --release
```

The binary will be located at `target/release/wol-proxy`.

## Usage

```bash
sudo ./wol-proxy --listen-interface eth0 --broadcast-interface eth1
```

### Options

- `-l, --listen-interface <INTERFACE>`: Network interface to listen on (e.g., eth0)
- `-b, --broadcast-interface <INTERFACE>`: Network interface to broadcast on (e.g., eth1)
- `-p, --port <PORT>`: Port to listen on (default: 9)

### Example

```bash
# Listen on eth0, broadcast to eth1
sudo ./wol-proxy -l eth0 -b eth1

# Custom port
sudo ./wol-proxy -l eth0 -b eth1 -p 9000
```

## Logging

The proxy uses `env_logger` for logging. Set the `RUST_LOG` environment variable to control log levels:

```bash
RUST_LOG=info sudo -E ./wol-proxy -l eth0 -b eth1
RUST_LOG=debug sudo -E ./wol-proxy -l eth0 -b eth1
```

## Installation as systemd Service

1. Build the release binary:
   ```bash
   cargo build --release
   ```

2. Copy the binary to a system location:
   ```bash
   sudo cp target/release/wol-proxy /usr/local/bin/
   ```

3. Edit `wol-proxy.service` to match your network interfaces:
   ```bash
   # Change eth0 and eth1 to your actual interface names
   ExecStart=/usr/local/bin/wol-proxy --listen-interface eth0 --broadcast-interface eth1
   ```

4. Install and enable the service:
   ```bash
   sudo cp wol-proxy.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable wol-proxy
   sudo systemctl start wol-proxy
   ```

5. Check status:
   ```bash
   sudo systemctl status wol-proxy
   sudo journalctl -u wol-proxy -f
   ```

## Client Usage

Clients should send WoL magic packets to the proxy's IP address (not broadcast):

```bash
# Using wakeonlan tool
wakeonlan -i <proxy-ip> AA:BB:CC:DD:EE:FF

# Using etherwake
etherwake -i eth0 -b AA:BB:CC:DD:EE:FF <proxy-ip>
```

### Example
If your proxy is running on `10.10.2.1` and you want to wake a machine with MAC `1c:b7:2c:af:91:9e` on the target network:

```bash
wakeonlan -i 10.10.2.1 1c:b7:2c:af:91:9e
```

## Testing

1. Start the proxy with logging:
   ```bash
   sudo RUST_LOG=info ./wol-proxy -l eth0.2 -b eth0
   ```

2. From a client on the listen network, send a WoL packet to the proxy's IP:
   ```bash
   wakeonlan -i 10.10.2.1 1c:b7:2c:af:91:9e
   ```

3. Check the proxy logs for confirmation:
   ```
   [INFO] Received 102 bytes from 10.10.2.193:45751
   [INFO] Valid WoL packet for MAC: 1C:B7:2C:AF:91:9E
   [INFO] Forwarded 102 bytes to 10.66.66.255:9 for MAC 1C:B7:2C:AF:91:9E
   ```

4. Verify the packet is broadcast on the target network:
   ```bash
   sudo tcpdump -i eth0 'udp port 9' -vv -X
   ```

## How It Works

1. Client on Network 1 sends a WoL magic packet to the proxy's IP address
2. Proxy receives the packet on the listen interface
3. Proxy validates the magic packet format (6 bytes 0xFF + MAC × 16)
4. Proxy broadcasts the packet on Network 2's broadcast address
5. Target machine on Network 2 receives the broadcast and wakes up

**Note**: The proxy determines the broadcast address automatically from the interface configuration.

## Requirements

- Rust 1.70 or later
- Linux with `iproute2` utilities (`ip` command)
- Root privileges (needed to bind to port 9 and send broadcast packets)
