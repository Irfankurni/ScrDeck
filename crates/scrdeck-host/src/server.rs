use super::session::handle_client_session;
use crate::telemetry::{TelemetryMetrics, TelemetryTracker};
use scrdeck_core::clipboard::ClipboardManager;
use scrdeck_core::discovery::HostBroadcaster;
use scrdeck_core::error::Result;
use scrdeck_core::transport::QuicServer;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

pub struct HostServer {
    port: u16,
    device_name: String,
    clipboard_poll: Duration,
    tracker: Arc<TelemetryTracker>,
}

impl HostServer {
    pub fn new(port: u16, device_name: String, clipboard_poll: Duration) -> Self {
        let metrics = Arc::new(tokio::sync::RwLock::new(TelemetryMetrics::default()));
        Self::with_tracker(port, device_name, clipboard_poll, Arc::new(TelemetryTracker::new(metrics)))
    }

    pub fn with_tracker(
        port: u16,
        device_name: String,
        clipboard_poll: Duration,
        tracker: Arc<TelemetryTracker>,
    ) -> Self {
        Self {
            port,
            device_name,
            clipboard_poll,
            tracker,
        }
    }

    pub async fn run(self) -> Result<()> {
        let bind_addr: SocketAddr = format!("0.0.0.0:{}", self.port)
            .parse()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

        let server = QuicServer::bind(bind_addr)?;
        let local_addr = server.local_addr()?;

        tracing::info!("QUIC Transport Server listening on {local_addr}");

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
                            tokio::spawn(async move {
                                handle_client_session(conn, clipboard, poll_interval, tracker).await;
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
        server.close();
        tracing::info!("ScrDeck Host stopped cleanly.");
        Ok(())
    }
}
