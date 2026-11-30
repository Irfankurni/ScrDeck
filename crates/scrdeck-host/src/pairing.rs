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

/// Percent-encodes query parameter characters so host names with spaces/symbols stay valid URIs.
fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Generates pairing information including LAN IP, 6-digit PIN, and an SVG QR code
pub fn generate_pairing_info(port: u16, host_name: &str) -> PairingInfo {
    generate_pairing_info_with_fingerprint(port, host_name, None)
}

/// Generates pairing information, optionally embedding the host TLS certificate SHA-256 fingerprint.
pub fn generate_pairing_info_with_fingerprint(
    port: u16,
    host_name: &str,
    cert_fingerprint: Option<&str>,
) -> PairingInfo {
    let local_ip = get_local_ip().unwrap_or_else(|| "127.0.0.1".to_string());
    let pin = generate_pin();
    let encoded_name = url_encode_component(host_name);
    let uri = match cert_fingerprint.filter(|fp| !fp.is_empty()) {
        Some(fp) => {
            let encoded_fp = url_encode_component(fp);
            format!("scrdeck://connect?ip={local_ip}&port={port}&pin={pin}&name={encoded_name}&fp={encoded_fp}")
        }
        None => format!("scrdeck://connect?ip={local_ip}&port={port}&pin={pin}&name={encoded_name}"),
    };

    let qr_svg = match QrCode::new(uri.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(220, 220)
            .quiet_zone(true)
            .dark_color(svg::Color("#090d16"))
            .light_color(svg::Color("#ffffff"))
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

/// Generates a cryptographically random 6-digit verification PIN using OS CSPRNG
pub fn generate_pin() -> String {
    use ring::rand::{SecureRandom, SystemRandom};
    let rng = SystemRandom::new();
    let mut buf = [0u8; 4];
    if rng.fill(&mut buf).is_ok() {
        let val = u32::from_le_bytes(buf);
        let pin_num = (val % 900_000) + 100_000;
        return pin_num.to_string();
    }
    // Fallback should never be reached on supported OSes
    "000000".to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pairing_info_qr_high_contrast_and_uri_encoding() {
        let info = generate_pairing_info(7878, "My Linux PC");
        assert_eq!(info.port, 7878);
        assert_eq!(info.pin.len(), 6);
        assert!(info.uri.starts_with("scrdeck://connect?ip="));
        assert!(info.uri.contains("name=My%20Linux%20PC"));
        assert!(info.qr_svg.contains("#ffffff"));
        assert!(info.qr_svg.contains("#090d16"));
    }
}
