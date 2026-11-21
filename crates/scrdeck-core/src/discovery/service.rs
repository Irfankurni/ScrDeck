use crate::error::{Error, Result};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::collections::HashMap;

pub const SCRDECK_SERVICE_TYPE: &str = "_scrdeck._udp.local.";

/// Handles advertising a ScrDeck Host service over mDNS
pub struct HostBroadcaster {
    daemon: ServiceDaemon,
    fullname: String,
}

impl HostBroadcaster {
    /// Broadcasts a ScrDeck Host on the LAN via mDNS-SD
    pub fn start(
        instance_name: &str,
        port: u16,
        device_name: &str,
        os_type: &str,
    ) -> Result<Self> {
        let daemon = ServiceDaemon::new().map_err(|e| Error::Discovery(e.to_string()))?;

        let mut properties = HashMap::new();
        properties.insert("name".to_string(), device_name.to_string());
        properties.insert("os".to_string(), os_type.to_string());
        properties.insert("ver".to_string(), env!("CARGO_PKG_VERSION").to_string());

        let host_name = format!("{instance_name}.local.");
        let service_info = ServiceInfo::new(
            SCRDECK_SERVICE_TYPE,
            instance_name,
            &host_name,
            "", // mdns-sd will automatically pick local network interface IPs
            port,
            properties,
        )
        .map_err(|e| Error::Discovery(e.to_string()))?;

        let fullname = service_info.get_fullname().to_string();

        daemon
            .register(service_info)
            .map_err(|e| Error::Discovery(e.to_string()))?;

        Ok(Self { daemon, fullname })
    }

    /// Explicitly unregisters the broadcast service
    pub fn stop(self) -> Result<()> {
        let _ = self
            .daemon
            .unregister(&self.fullname)
            .map_err(|e| Error::Discovery(e.to_string()))?;
        let _ = self.daemon.shutdown();
        Ok(())
    }
}

impl Drop for HostBroadcaster {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.fullname);
    }
}
