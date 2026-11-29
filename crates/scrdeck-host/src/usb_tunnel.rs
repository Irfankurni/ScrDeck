use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::process::Command;

/// Maximum QUIC UDP datagram payload size framed over the USB TCP relay.
const MAX_DATAGRAM_BYTES: usize = 65_507;

/// Runs a local TCP-to-UDP framing relay on `127.0.0.1:relay_port` forwarding
/// QUIC UDP datagrams to `127.0.0.1:quic_port`. Designed for `adb reverse`.
pub async fn run_usb_tcp_relay(relay_port: u16, quic_port: u16) {
    let bind_addr = format!("127.0.0.1:{relay_port}");
    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("USB TCP relay failed to bind {bind_addr}: {e}");
            return;
        }
    };

    tracing::info!("USB ADB TCP-to-UDP relay listening on {bind_addr} -> 127.0.0.1:{quic_port}");

    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                tracing::debug!("USB relay accepted connection from {peer}");
                tokio::spawn(async move {
                    if let Err(e) = bridge_tcp_to_udp(stream, quic_port).await {
                        tracing::debug!("USB relay session closed ({peer}): {e}");
                    }
                });
            }
            Err(e) => {
                tracing::warn!("USB relay accept error: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

async fn bridge_tcp_to_udp(stream: TcpStream, quic_port: u16) -> std::io::Result<()> {
    let _ = stream.set_nodelay(true);
    let udp = UdpSocket::bind("127.0.0.1:0").await?;
    udp.connect(format!("127.0.0.1:{quic_port}")).await?;

    let (mut tcp_read, mut tcp_write) = stream.into_split();

    let mut tcp_buf = vec![0u8; MAX_DATAGRAM_BYTES];
    let mut udp_buf = vec![0u8; 2 + MAX_DATAGRAM_BYTES];

    loop {
        tokio::select! {
            res = tcp_read.read_u16() => {
                let len = res? as usize;
                if len == 0 || len > MAX_DATAGRAM_BYTES {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("Invalid framed datagram length: {len}"),
                    ));
                }
                tcp_read.read_exact(&mut tcp_buf[..len]).await?;
                udp.send(&tcp_buf[..len]).await?;
            }
            res = udp.recv(&mut udp_buf[2..]) => {
                let n = res?;
                if n > 0 && n <= MAX_DATAGRAM_BYTES {
                    udp_buf[..2].copy_from_slice(&(n as u16).to_be_bytes());
                    tcp_write.write_all(&udp_buf[..2 + n]).await?;
                }
            }
        }
    }
}

/// Periodically checks `adb devices` and configures `adb reverse tcp:<port> tcp:<port>`
/// automatically whenever an Android device is plugged in with USB debugging enabled.
pub async fn run_adb_reverse_watcher(relay_port: u16, adb_active: Arc<AtomicBool>) {
    let Some(adb_bin) = find_adb_binary() else {
        tracing::info!(
            "ADB binary not found in PATH or standard SDK folders; ADB auto-forwarding disabled (Direct USB AOA & manual adb reverse remain available)"
        );
        return;
    };

    tracing::info!("ADB USB auto-reverse watcher active using {}", adb_bin.display());

    let mut forwarded_serials: HashSet<String> = HashSet::new();
    let mut warned_unauthorized: HashSet<String> = HashSet::new();
    let reverse_spec = format!("tcp:{relay_port}");

    loop {
        if let Ok(Ok(output)) = tokio::time::timeout(
            Duration::from_secs(2),
            Command::new(&adb_bin).arg("devices").output(),
        )
        .await
        {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let (ready, unauthorized) = parse_adb_devices(&stdout);
                adb_active.store(!ready.is_empty(), Ordering::Relaxed);

                for serial in &unauthorized {
                    if warned_unauthorized.insert(serial.clone()) {
                        tracing::warn!(
                            "USB device {serial} is unauthorized — accept the USB Debugging prompt on the tablet"
                        );
                    }
                }
                warned_unauthorized.retain(|s| unauthorized.contains(s));

                // Forget disconnected devices so re-plugging re-applies `adb reverse`
                forwarded_serials.retain(|s| ready.contains(s));

                for serial in ready {
                    if forwarded_serials.contains(&serial) {
                        continue;
                    }
                    let rev = tokio::time::timeout(
                        Duration::from_secs(2),
                        Command::new(&adb_bin)
                            .args(["-s", &serial, "reverse", &reverse_spec, &reverse_spec])
                            .output(),
                    )
                    .await;

                    match rev {
                        Ok(Ok(out)) if out.status.success() => {
                            tracing::info!(
                                "USB ADB reverse active for {serial} ({reverse_spec} -> {reverse_spec})"
                            );
                            forwarded_serials.insert(serial);
                        }
                        Ok(Ok(out)) => {
                            let err = String::from_utf8_lossy(&out.stderr);
                            tracing::debug!("adb reverse failed for {serial}: {}", err.trim());
                        }
                        _ => {}
                    }
                }
            }
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Parses `adb devices` stdout into `(authorized_serials, unauthorized_serials)`.
pub fn parse_adb_devices(stdout: &str) -> (HashSet<String>, HashSet<String>) {
    let mut ready = HashSet::new();
    let mut unauthorized = HashSet::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("List of devices") || trimmed.starts_with('*') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        match state {
            "device" => {
                ready.insert(serial.to_string());
            }
            "unauthorized" => {
                unauthorized.insert(serial.to_string());
            }
            _ => {}
        }
    }

    (ready, unauthorized)
}

fn find_adb_binary() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "adb.exe" } else { "adb" };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let mut sdk_roots: Vec<PathBuf> = Vec::new();
    for env_key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(val) = std::env::var_os(env_key) {
            sdk_roots.push(PathBuf::from(val));
        }
    }

    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        sdk_roots.push(home.join("Android/Sdk"));
        sdk_roots.push(home.join("Library/Android/sdk"));
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        sdk_roots.push(PathBuf::from(local_app_data).join("Android/Sdk"));
    }

    for root in sdk_roots {
        let candidate = root.join("platform-tools").join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_adb_devices_output() {
        let sample = "\
List of devices attached
* daemon not running; starting now at tcp:5037
* daemon started successfully
RZ8N901ABCD\tdevice
192.168.1.50:5555\tunauthorized
emulator-5554\toffline
";
        let (ready, unauth) = parse_adb_devices(sample);
        assert_eq!(ready.len(), 1);
        assert!(ready.contains("RZ8N901ABCD"));
        assert_eq!(unauth.len(), 1);
        assert!(unauth.contains("192.168.1.50:5555"));
    }

    #[tokio::test]
    async fn test_usb_tcp_relay_roundtrip() {
        // Bind mock UDP echo server
        let echo_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let echo_port = echo_udp.local_addr().unwrap().port();
        let echo_task = tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            if let Ok((n, peer)) = echo_udp.recv_from(&mut buf).await {
                let _ = echo_udp.send_to(&buf[..n], peer).await;
            }
        });

        // Bind TCP relay listener on ephemeral port
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay_port = listener.local_addr().unwrap().port();
        let relay_task = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                let _ = bridge_tcp_to_udp(stream, echo_port).await;
            }
        });

        let mut client = TcpStream::connect(format!("127.0.0.1:{relay_port}"))
            .await
            .unwrap();
        let payload = b"scrdeck-quic-usb-test";
        client.write_u16(payload.len() as u16).await.unwrap();
        client.write_all(payload).await.unwrap();

        let resp_len = client.read_u16().await.unwrap() as usize;
        assert_eq!(resp_len, payload.len());
        let mut resp = vec![0u8; resp_len];
        client.read_exact(&mut resp).await.unwrap();
        assert_eq!(&resp, payload);

        drop(client);
        echo_task.abort();
        relay_task.abort();
    }
}
