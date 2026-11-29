use nusb::descriptors::TransferType;
use nusb::transfer::{Bulk, ControlIn, ControlOut, ControlType, Direction, In, Out, Recipient};
use nusb::{Device, DeviceInfo, MaybeFuture};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MAX_DATAGRAM_BYTES: usize = 65_507;

/// Google Android Open Accessory vendor & product IDs.
pub const AOA_VENDOR_ID: u16 = 0x18D1;
pub const AOA_PID_ACCESSORY: u16 = 0x2D00;
pub const AOA_PID_ACCESSORY_ADB: u16 = 0x2D01;

const AOA_GET_PROTOCOL: u8 = 51;
const AOA_SEND_STRING: u8 = 52;
const AOA_START_ACCESSORY: u8 = 53;

const AOA_MANUFACTURER: &[u8] = b"ScrDeck\0";
const AOA_MODEL: &[u8] = b"ScrDeck Display\0";
const AOA_DESCRIPTION: &[u8] = b"ScrDeck Low-Latency USB Display\0";
const AOA_VERSION: &[u8] = b"1.0\0";
const AOA_URI: &[u8] = b"https://github.com/Irfankurni/ScrDeck\0";
const AOA_SERIAL: &[u8] = b"0001\0";

type UsbDeviceKey = (String, u8, u16, u16);

pub fn is_aoa_device(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == AOA_VENDOR_ID && (product_id == AOA_PID_ACCESSORY || product_id == AOA_PID_ACCESSORY_ADB)
}

/// Filters out hubs, HID peripherals, audio, cameras, and mass-storage drives
/// so AOA probing only touches composite/MTP/vendor-specific mobile devices.
pub fn is_aoa_probe_candidate(device_class: u8, vendor_id: u16, product_id: u16) -> bool {
    if is_aoa_device(vendor_id, product_id) {
        return false;
    }
    if vendor_id == 0x1d6b {
        return false; // Linux Foundation root hub
    }
    matches!(device_class, 0x00 | 0x02 | 0x06 | 0xEF | 0xFF)
}

/// Encodes a single QUIC UDP datagram into a 2-byte big-endian length-prefixed USB frame.
pub fn write_usb_frame(writer: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
    if payload.is_empty() || payload.len() > MAX_DATAGRAM_BYTES {
        return Ok(());
    }
    let len_be = (payload.len() as u16).to_be_bytes();
    let mut frame = Vec::with_capacity(2 + payload.len());
    frame.extend_from_slice(&len_be);
    frame.extend_from_slice(payload);
    writer.write_all(&frame)?;
    writer.flush()
}

/// Reads a single 2-byte big-endian length-prefixed USB frame into `buf`.
pub fn read_usb_frame(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut hdr = [0u8; 2];
    reader.read_exact(&mut hdr)?;
    let len = u16::from_be_bytes(hdr) as usize;
    if len == 0 || len > buf.len() || len > MAX_DATAGRAM_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Invalid USB framed datagram length: {len}"),
        ));
    }
    reader.read_exact(&mut buf[..len])?;
    Ok(len)
}

fn device_key(info: &DeviceInfo) -> UsbDeviceKey {
    (
        info.bus_id().to_string(),
        info.device_address(),
        info.vendor_id(),
        info.product_id(),
    )
}

/// Watches USB devices and provides plug-and-play Direct USB AOA transport
/// whenever an Android device without authorized ADB is attached.
pub async fn run_usb_aoa_watcher(quic_port: u16, adb_active: Arc<AtomicBool>) {
    tracing::info!("Direct USB (AOA) watcher active -> 127.0.0.1:{quic_port}");

    let active_aoa: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let mut probed: HashSet<UsbDeviceKey> = HashSet::new();

    loop {
        let devices: Vec<DeviceInfo> = match nusb::list_devices().wait() {
            Ok(iter) => iter.collect(),
            Err(e) => {
                tracing::debug!("USB device scan error: {e}");
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };

        let present_keys: HashSet<UsbDeviceKey> = devices.iter().map(device_key).collect();
        probed.retain(|k| present_keys.contains(k));

        // 1. Attach to any already-switched Android Open Accessory device
        if !active_aoa.load(Ordering::Relaxed) {
            if let Some(aoa_info) = devices
                .iter()
                .find(|d| is_aoa_device(d.vendor_id(), d.product_id()))
                .cloned()
            {
                let key = device_key(&aoa_info);
                active_aoa.store(true, Ordering::Relaxed);
                let flag = Arc::clone(&active_aoa);
                std::thread::Builder::new()
                    .name("ScrDeck-UsbAoaRelay".to_string())
                    .spawn(move || {
                        if let Err(e) = run_aoa_relay_blocking(aoa_info, quic_port) {
                            tracing::debug!("Direct USB AOA relay ended ({key:?}): {e}");
                        }
                        flag.store(false, Ordering::Relaxed);
                    })
                    .ok();
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        }

        // 2. When no ADB authorized session and no AOA gadget active, probe non-ADB Android devices
        if !active_aoa.load(Ordering::Relaxed) && !adb_active.load(Ordering::Relaxed) {
            for dev_info in &devices {
                if !is_aoa_probe_candidate(
                    dev_info.class(),
                    dev_info.vendor_id(),
                    dev_info.product_id(),
                ) {
                    continue;
                }
                let key = device_key(dev_info);
                if !probed.insert(key.clone()) {
                    continue;
                }
                let info_clone = dev_info.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    try_switch_to_aoa(&info_clone);
                })
                .await;
            }
        }

        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
}

fn try_switch_to_aoa(info: &DeviceInfo) {
    let device = match info.open().wait() {
        Ok(d) => d,
        Err(e) => {
            if e.kind() == nusb::ErrorKind::PermissionDenied {
                tracing::info!(
                    "USB device {:04x}:{:04x} denied non-root open (install 70-scrdeck-usb.rules or use ADB/USB Tethering)",
                    info.vendor_id(),
                    info.product_id()
                );
            }
            return;
        }
    };

    // On Windows (WinUSB), control transfers require a claimed Interface handle;
    // on Linux/macOS, Device::control_in/out works directly without detaching kernel drivers.
    #[cfg(target_os = "windows")]
    let ctrl_handle = match device.claim_interface(0).wait() {
        Ok(iface) => iface,
        Err(_) => return,
    };
    #[cfg(not(target_os = "windows"))]
    let ctrl_handle = &device;

    let proto = match ctrl_handle
        .control_in(
            ControlIn {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request: AOA_GET_PROTOCOL,
                value: 0,
                index: 0,
                length: 2,
            },
            Duration::from_millis(400),
        )
        .wait()
    {
        Ok(bytes) if bytes.len() == 2 => u16::from_le_bytes([bytes[0], bytes[1]]),
        _ => return,
    };

    if proto < 1 {
        return;
    }

    let strings: [(u16, &[u8]); 6] = [
        (0, AOA_MANUFACTURER),
        (1, AOA_MODEL),
        (2, AOA_DESCRIPTION),
        (3, AOA_VERSION),
        (4, AOA_URI),
        (5, AOA_SERIAL),
    ];

    for (idx, val) in strings {
        if let Err(e) = ctrl_handle
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request: AOA_SEND_STRING,
                    value: 0,
                    index: idx,
                    data: val,
                },
                Duration::from_millis(400),
            )
            .wait()
        {
            tracing::debug!("AOA string {idx} failed for {:04x}:{:04x}: {e}", info.vendor_id(), info.product_id());
            return;
        }
    }

    match ctrl_handle
        .control_out(
            ControlOut {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request: AOA_START_ACCESSORY,
                value: 0,
                index: 0,
                data: &[],
            },
            Duration::from_millis(500),
        )
        .wait()
    {
        Ok(()) => tracing::info!(
            "Switched USB device {:04x}:{:04x} into Direct USB AOA accessory mode",
            info.vendor_id(),
            info.product_id()
        ),
        Err(e) => tracing::debug!(
            "AOA start failed for {:04x}:{:04x}: {e}",
            info.vendor_id(),
            info.product_id()
        ),
    }
}

fn find_bulk_endpoints(device: &Device) -> Result<(u8, u8, u8), String> {
    let config = device
        .active_configuration()
        .map_err(|e| format!("Missing active USB configuration: {e}"))?;

    for iface_group in config.interfaces() {
        for alt in iface_group.alt_settings() {
            if alt.alternate_setting() != 0 {
                continue;
            }
            let mut ep_in = None;
            let mut ep_out = None;
            for ep in alt.endpoints() {
                if ep.transfer_type() == TransferType::Bulk {
                    match ep.direction() {
                        Direction::In if ep_in.is_none() => ep_in = Some(ep.address()),
                        Direction::Out if ep_out.is_none() => ep_out = Some(ep.address()),
                        _ => {}
                    }
                }
            }
            if let (Some(i), Some(o)) = (ep_in, ep_out) {
                return Ok((alt.interface_number(), i, o));
            }
        }
    }

    Err("No USB Bulk IN/OUT endpoint pair found on AOA device".to_string())
}

fn run_aoa_relay_blocking(info: DeviceInfo, quic_port: u16) -> Result<(), String> {
    let device = info
        .open()
        .wait()
        .map_err(|e| format!("Failed opening AOA device {:04x}:{:04x}: {e}", info.vendor_id(), info.product_id()))?;

    let (iface_num, ep_in_addr, ep_out_addr) = find_bulk_endpoints(&device)?;
    let iface = device
        .claim_interface(iface_num)
        .wait()
        .map_err(|e| format!("Failed claiming AOA interface {iface_num}: {e}"))?;

    let mut usb_in = iface
        .endpoint::<Bulk, In>(ep_in_addr)
        .map_err(|e| format!("Bulk IN endpoint error: {e}"))?
        .reader(16_384)
        .with_num_transfers(4);

    let mut usb_out = iface
        .endpoint::<Bulk, Out>(ep_out_addr)
        .map_err(|e| format!("Bulk OUT endpoint error: {e}"))?
        .writer(16_384)
        .with_num_transfers(4);

    let udp_send = UdpSocket::bind("127.0.0.1:0").map_err(|e| format!("UDP bind error: {e}"))?;
    udp_send
        .connect(format!("127.0.0.1:{quic_port}"))
        .map_err(|e| format!("UDP connect error: {e}"))?;
    udp_send
        .set_read_timeout(Some(Duration::from_millis(250)))
        .ok();
    let udp_recv = udp_send
        .try_clone()
        .map_err(|e| format!("UDP clone error: {e}"))?;

    tracing::info!(
        "Direct USB AOA tunnel connected ({:04x}:{:04x}, iface={iface_num}, in=0x{ep_in_addr:02x}, out=0x{ep_out_addr:02x}) -> 127.0.0.1:{quic_port}",
        info.vendor_id(),
        info.product_id()
    );

    let stop = Arc::new(AtomicBool::new(false));
    let stop_udp = Arc::clone(&stop);
    let stop_tx = Arc::clone(&stop);
    let (udp_tx, udp_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(512);

    // Drain Host QUIC UDP continuously so kernel socket buffer never overflows during USB bursts
    let udp_rx_handle = std::thread::Builder::new()
        .name("ScrDeck-UsbAoaUdpRx".to_string())
        .spawn(move || {
            let mut pkt = vec![0u8; MAX_DATAGRAM_BYTES];
            while !stop_udp.load(Ordering::Relaxed) {
                match udp_recv.recv(&mut pkt) {
                    Ok(n) if n > 0 && n <= MAX_DATAGRAM_BYTES => {
                        if udp_tx.try_send(pkt[..n].to_vec()).is_err() {
                            // Drop oldest/overflow only if USB writer is completely stalled
                        }
                    }
                    Ok(_) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    Err(_) => break,
                }
            }
            stop_udp.store(true, Ordering::Relaxed);
        })
        .map_err(|e| format!("Failed spawning AOA UDP reader thread: {e}"))?;

    // Host QUIC UDP -> Android AOA Bulk OUT (batched up to 32 KB per flush_end)
    let tx_handle = std::thread::Builder::new()
        .name("ScrDeck-UsbAoaOut".to_string())
        .spawn(move || {
            const MAX_BATCH_BYTES: usize = 32_768;
            let mut batch = Vec::with_capacity(MAX_BATCH_BYTES);
            while !stop_tx.load(Ordering::Relaxed) {
                let first = match udp_rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(pkt) => pkt,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                };

                batch.clear();
                batch.extend_from_slice(&(first.len() as u16).to_be_bytes());
                batch.extend_from_slice(&first);

                while batch.len() < MAX_BATCH_BYTES {
                    match udp_rx.try_recv() {
                        Ok(pkt) => {
                            if batch.len() + 2 + pkt.len() > MAX_BATCH_BYTES {
                                // Flush current batch first, then send this packet in next batch
                                if usb_out.write_all(&batch).is_err() || usb_out.flush_end().is_err()
                                {
                                    stop_tx.store(true, Ordering::Relaxed);
                                    return;
                                }
                                batch.clear();
                            }
                            batch.extend_from_slice(&(pkt.len() as u16).to_be_bytes());
                            batch.extend_from_slice(&pkt);
                        }
                        Err(_) => break,
                    }
                }

                // flush_end() sends a short/ZLP delimiter so Android f_accessory 16KB reads return immediately
                if usb_out.write_all(&batch).is_err() || usb_out.flush_end().is_err() {
                    break;
                }
            }
            stop_tx.store(true, Ordering::Relaxed);
        })
        .map_err(|e| format!("Failed spawning AOA writer thread: {e}"))?;

    // Android AOA Bulk IN -> Host QUIC UDP
    let mut in_buf = vec![0u8; MAX_DATAGRAM_BYTES];
    while !stop.load(Ordering::Relaxed) {
        match read_usb_frame(&mut usb_in, &mut in_buf) {
            Ok(n) => {
                if udp_send.send(&in_buf[..n]).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    stop.store(true, Ordering::Relaxed);
    let _ = udp_rx_handle.join();
    let _ = tx_handle.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_aoa_device_and_candidate_filtering() {
        assert!(is_aoa_device(AOA_VENDOR_ID, AOA_PID_ACCESSORY));
        assert!(is_aoa_device(AOA_VENDOR_ID, AOA_PID_ACCESSORY_ADB));
        assert!(!is_aoa_device(AOA_VENDOR_ID, 0x4ee7));
        assert!(!is_aoa_probe_candidate(0x00, AOA_VENDOR_ID, AOA_PID_ACCESSORY));
        assert!(!is_aoa_probe_candidate(0x09, 0x1d6b, 0x0003)); // root hub
        assert!(!is_aoa_probe_candidate(0x03, 0x046d, 0xc542)); // HID mouse
        assert!(is_aoa_probe_candidate(0x00, 0x22d9, 0x2765)); // composite phone
        assert!(is_aoa_probe_candidate(0x06, 0x18d1, 0x4ee1)); // MTP/PTP phone
    }

    #[test]
    fn test_usb_frame_roundtrip() {
        let mut wire = Vec::new();
        let payload = b"scrdeck-quic-usb-datagram";
        write_usb_frame(&mut wire, payload).unwrap();

        let mut cursor = Cursor::new(wire);
        let mut out = vec![0u8; 128];
        let n = read_usb_frame(&mut cursor, &mut out).unwrap();
        assert_eq!(&out[..n], payload);
    }
}
