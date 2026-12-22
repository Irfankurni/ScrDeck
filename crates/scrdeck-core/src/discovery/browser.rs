use super::service::SCRDECK_SERVICE_TYPE;
use crate::error::{Error, Result};
use mdns_sd::{Receiver, ServiceDaemon, ServiceEvent};
use std::net::IpAddr;
use std::time::Duration;

/// Representation of a discovered ScrDeck Host on the LAN
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredHost {
    pub fullname: String,
    pub instance_name: String,
    pub host_name: String,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
    pub device_name: String,
    pub os_type: String,
    pub version: String,
}

/// Browser for discovering ScrDeck Hosts on the local network
pub struct DeviceBrowser {
    daemon: ServiceDaemon,
    receiver: Receiver<ServiceEvent>,
}

impl DeviceBrowser {
    /// Starts browsing for ScrDeck hosts on the local network
    pub fn start() -> Result<Self> {
        let daemon = ServiceDaemon::new().map_err(|e| Error::Discovery(e.to_string()))?;
        let receiver = daemon
            .browse(SCRDECK_SERVICE_TYPE)
            .map_err(|e| Error::Discovery(e.to_string()))?;

        Ok(Self { daemon, receiver })
    }

    /// Tries to receive the next discovery event within `timeout`.
    /// Returns `Some(DiscoveredHost)` if a host was resolved.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<Option<DiscoveredHost>> {
        match self.receiver.recv_timeout(timeout) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let instance_name = info.get_fullname().split('.').next().unwrap_or("").to_string();
                let host_name = info.get_hostname().to_string();
                let port = info.get_port();
                let addresses: Vec<IpAddr> = info
                    .get_addresses()
                    .iter()
                    .map(|ip| ip.to_ip_addr())
                    .collect();

                let device_name = info
                    .get_property_val_str("name")
                    .unwrap_or("Unknown")
                    .to_string();
                let os_type = info
                    .get_property_val_str("os")
                    .unwrap_or("Unknown")
                    .to_string();
                let version = info
                    .get_property_val_str("ver")
                    .unwrap_or("Unknown")
                    .to_string();

                Ok(Some(DiscoveredHost {
                    fullname: info.get_fullname().to_string(),
                    instance_name,
                    host_name,
                    port,
                    addresses,
                    device_name,
                    os_type,
                    version,
                }))
            }
            Ok(_) => Ok(None),
            Err(mdns_sd::RecvTimeoutError::Timeout) => Ok(None),
            Err(mdns_sd::RecvTimeoutError::Disconnected) => {
                Err(Error::Discovery("Service browser channel disconnected".into()))
            }
        }
    }

    /// Stops browsing and shuts down the daemon
    pub fn stop(self) -> Result<()> {
        let _ = self
            .daemon
            .stop_browse(SCRDECK_SERVICE_TYPE)
            .map_err(|e| Error::Discovery(e.to_string()))?;
        let _ = self.daemon.shutdown();
        Ok(())
    }
}
