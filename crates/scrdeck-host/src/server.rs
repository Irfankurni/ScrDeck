use super::session::{handle_client_session, AuthRateLimiter};
use crate::pairing::generate_pin;
use crate::settings::HostSettings;
use crate::telemetry::{TelemetryMetrics, TelemetryTracker};
use scrdeck_core::clipboard::ClipboardManager;
use scrdeck_core::discovery::HostBroadcaster;
use scrdeck_core::error::Result;
use scrdeck_core::transport::QuicServer;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, RwLock};

pub struct HostServer {
    port: u16,
    device_name: String,
    clipboard_poll: Duration,
    tracker: Arc<TelemetryTracker>,
    settings: Arc<RwLock<HostSettings>>,
    active_pin: Arc<RwLock<Option<String>>>,
    cert_fingerprint: Arc<RwLock<Option<String>>>,
}

impl HostServer {
    pub fn new(port: u16, device_name: String, clipboard_poll: Duration) -> Self {
        let metrics = Arc::new(RwLock::new(TelemetryMetrics::default()));
        Self::with_tracker(
            port,
            device_name,
            clipboard_poll,
            Arc::new(TelemetryTracker::new(metrics)),
        )
    }

    pub fn with_tracker(
        port: u16,
        device_name: String,
        clipboard_poll: Duration,
        tracker: Arc<TelemetryTracker>,
    ) -> Self {
        Self::with_settings_and_tracker(
            port,
            device_name,
            clipboard_poll,
            tracker,
            Arc::new(RwLock::new(HostSettings::default())),
        )
    }

    pub fn with_settings_and_tracker(
        port: u16,
        device_name: String,
        clipboard_poll: Duration,
        tracker: Arc<TelemetryTracker>,
        settings: Arc<RwLock<HostSettings>>,
    ) -> Self {
        Self::with_auth(
            port,
            device_name,
            clipboard_poll,
            tracker,
            settings,
            Arc::new(RwLock::new(Some(generate_pin()))),
            Arc::new(RwLock::new(None)),
        )
    }

    pub fn with_auth(
        port: u16,
        device_name: String,
        clipboard_poll: Duration,
        tracker: Arc<TelemetryTracker>,
        settings: Arc<RwLock<HostSettings>>,
        active_pin: Arc<RwLock<Option<String>>>,
        cert_fingerprint: Arc<RwLock<Option<String>>>,
    ) -> Self {
        Self {
            port,
            device_name,
            clipboard_poll,
            tracker,
            settings,
            active_pin,
            cert_fingerprint,
        }
    }

    pub fn active_pin_handle(&self) -> Arc<RwLock<Option<String>>> {
        Arc::clone(&self.active_pin)
    }

    pub async fn run(self) -> Result<()> {
        let bind_addr: SocketAddr = format!("0.0.0.0:{}", self.port)
            .parse()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

        let server = QuicServer::bind(bind_addr)?;
        let local_addr = server.local_addr()?;
        let usb_relay_port = local_addr.port().checked_add(1).unwrap_or(7879);
        {
            let mut fp = self.cert_fingerprint.write().await;
            *fp = Some(server.cert_fingerprint().to_string());
        }
        {
            let mut pin_guard = self.active_pin.write().await;
            if pin_guard.is_none() {
                *pin_guard = Some(generate_pin());
            }
            if let Some(pin) = pin_guard.as_deref() {
                tracing::info!("Pairing PIN active (length={}): {pin}", pin.len());
            }
        }
        let rate_limiter = Arc::new(Mutex::new(AuthRateLimiter::default()));

        tracing::info!("QUIC Transport Server listening on {local_addr}");

        // Start ADB USB TCP-to-UDP relay + auto-reverse watcher + Direct USB AOA watcher
        let adb_active = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let relay_handle = tokio::spawn(crate::usb_tunnel::run_usb_tcp_relay(
            usb_relay_port,
            local_addr.port(),
        ));
        let adb_handle = tokio::spawn(crate::usb_tunnel::run_adb_reverse_watcher(
            usb_relay_port,
            Arc::clone(&adb_active),
        ));
        let aoa_handle = tokio::spawn(crate::usb_aoa::run_usb_aoa_watcher(
            local_addr.port(),
            adb_active,
        ));

        // Start mDNS Broadcaster
        let instance_name = format!("ScrDeck-{}", self.device_name.replace(' ', "-"));
        let os_type = std::env::consts::OS;

        let broadcaster = match HostBroadcaster::start(
            &instance_name,
            self.port,
            &self.device_name,
            os_type,
        ) {
            Ok(b) => {
                tracing::info!(
                    "mDNS Service advertised: '{instance_name}' on port {} (OS: {os_type})",
                    self.port
                );
                Some(b)
            }
            Err(e) => {
                tracing::warn!("Failed to advertise mDNS service: {e}");
                None
            }
        };

        // Shared Universal Clipboard Manager
        let clipboard = Arc::new(Mutex::new(ClipboardManager::new(&self.device_name)));

        tracing::info!(
            "ScrDeck Host is ready! Universal Clipboard & Input Injection active."
        );
        tracing::info!("Press Ctrl+C to stop.");

        // Accept connection loop
        loop {
            tokio::select! {
                accepted = server.accept() => {
                    match accepted {
                        Ok(conn) => {
                            let clipboard = Arc::clone(&clipboard);
                            let poll_interval = self.clipboard_poll;
                            let tracker = Arc::clone(&self.tracker);
                            let settings = Arc::clone(&self.settings);
                            let active_pin = Arc::clone(&self.active_pin);
                            let rate_limiter = Arc::clone(&rate_limiter);
                            tokio::spawn(async move {
                                handle_client_session(conn, clipboard, poll_interval, tracker, settings, active_pin, rate_limiter).await;
                            });
                        }
                        Err(e) => {
                            tracing::error!("Error accepting QUIC connection: {e}");
                        }
                    }
                }
                _ = tokio::signal::ctrl_c() => {
                    tracing::info!("Shutdown signal received. Stopping ScrDeck Host...");
                    break;
                }
            }
        }

        if let Some(b) = broadcaster {
            let _ = b.stop();
        }
        relay_handle.abort();
        adb_handle.abort();
        aoa_handle.abort();
        server.close();
        tracing::info!("ScrDeck Host stopped cleanly.");
        Ok(())
    }
}
