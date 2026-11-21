use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PairingInfo {
    pub ip: String,
    pub port: u16,
    pub pin: String,
    pub uri: String,
    pub qr_svg: String,
}

/// Generates pairing information including LAN IP, 6-digit PIN, and an SVG QR code
pub fn generate_pairing_info(port: u16, host_name: &str) -> PairingInfo {
    let local_ip = get_local_ip().unwrap_or_else(|| "127.0.0.1".to_string());
    let pin = generate_pin();
    let uri = format!("scrdeck://connect?ip={local_ip}&port={port}&pin={pin}&name={host_name}");

    let qr_svg = match QrCode::new(uri.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(200, 200)
            .dark_color(svg::Color("#6366f1")) // Indigo/Purple accent
            .light_color(svg::Color("#0f172a")) // Dark Slate background
            .build(),
        Err(_) => String::new(),
    };

    PairingInfo {
        ip: local_ip,
        port,
        pin,
        uri,
        qr_svg,
    }
}

/// Generates a pseudo-random 6-digit verification PIN
fn generate_pin() -> String {
    use std::time::SystemTime;
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let pin_num = (nanos % 900000) + 100000;
    pin_num.to_string()
}

/// Discovers best non-loopback local IPv4 address
fn get_local_ip() -> Option<String> {
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for iface in interfaces {
            if !iface.is_loopback() {
                if let IpAddr::V4(addr) = iface.addr.ip() {
                    let octets = addr.octets();
                    // Prefer standard private LAN subnets (192.168.x.x, 10.x.x.x, 172.16-31.x.x)
                    if octets[0] == 192 && octets[1] == 168
                        || octets[0] == 10
                        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
                    {
                        return Some(addr.to_string());
                    }
                }
            }
        }
        // Fallback to any non-loopback IPv4
        for iface in if_addrs::get_if_addrs().unwrap_or_default() {
            if !iface.is_loopback() {
                if let IpAddr::V4(addr) = iface.addr.ip() {
                    return Some(addr.to_string());
                }
            }
        }
    }
    None
}
