//! Local LAN peer discovery via mDNS (`_rustylink._udp.local.`).

use crate::error::SyncError;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::net::IpAddr;
use tokio::sync::mpsc;

/// DNS-SD service type broadcasted by RustyLink peers.
pub const MDNS_SERVICE_TYPE: &str = "_rustylink._udp.local.";

/// Peer discovered on the local network via mDNS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub device_name: String,
    pub addresses: Vec<IpAddr>,
    pub port: u16,
    pub cert_fingerprint: Option<String>,
}

/// Manages mDNS advertisement and browsing for RustyLink peers.
pub struct MdnsDiscovery {
    daemon: ServiceDaemon,
    registered_fullname: Option<String>,
}

impl MdnsDiscovery {
    /// Starts the underlying mDNS daemon.
    pub fn new() -> Result<Self, SyncError> {
        let daemon = ServiceDaemon::new()
            .map_err(|err| SyncError::Discovery(format!("failed to start mDNS daemon: {err}")))?;
        Ok(Self {
            daemon,
            registered_fullname: None,
        })
    }

    /// Advertises this device on `_rustylink._udp.local.`.
    pub fn advertise(
        &mut self,
        device_id: &str,
        device_name: &str,
        port: u16,
        cert_fingerprint: &str,
    ) -> Result<(), SyncError> {
        let host_label = sanitize_dns_label(device_name);
        let host_name = format!("{host_label}.local.");
        let props = [("v", "1"), ("id", device_id), ("fp", cert_fingerprint)];

        let service_info = ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            device_id,
            &host_name,
            "",
            port,
            &props[..],
        )
        .map_err(|err| SyncError::Discovery(format!("invalid mDNS ServiceInfo: {err}")))?
        .enable_addr_auto();

        let fullname = service_info.get_fullname().to_string();
        self.daemon
            .register(service_info)
            .map_err(|err| SyncError::Discovery(format!("mDNS register failed: {err}")))?;
        self.registered_fullname = Some(fullname);
        Ok(())
    }

    /// Starts browsing for `_rustylink._udp.local.` peers and streams resolved results.
    pub fn browse(&self) -> Result<mpsc::Receiver<DiscoveredPeer>, SyncError> {
        let receiver = self
            .daemon
            .browse(MDNS_SERVICE_TYPE)
            .map_err(|err| SyncError::Discovery(format!("mDNS browse failed: {err}")))?;

        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            while let Ok(event) = receiver.recv_async().await {
                if let ServiceEvent::ServiceResolved(info) = event {
                    let props = info.get_properties();
                    let device_id = props
                        .get_property_val_str("id")
                        .unwrap_or_else(|| info.get_fullname())
                        .to_string();
                    let cert_fingerprint = props.get_property_val_str("fp").map(str::to_string);
                    let addresses = info
                        .get_addresses()
                        .iter()
                        .map(|scoped| scoped.to_ip_addr())
                        .collect();

                    let peer = DiscoveredPeer {
                        device_id,
                        device_name: info.get_hostname().trim_end_matches('.').to_string(),
                        addresses,
                        port: info.get_port(),
                        cert_fingerprint,
                    };
                    if tx.send(peer).await.is_err() {
                        break;
                    }
                }
            }
        });

        Ok(rx)
    }

    /// Unregisters our advertised service and shuts down the mDNS daemon.
    pub fn shutdown(self) -> Result<(), SyncError> {
        if let Some(fullname) = self.registered_fullname {
            let _ = self.daemon.unregister(&fullname);
        }
        let _ = self.daemon.shutdown();
        Ok(())
    }
}

fn sanitize_dns_label(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "rustylink-peer".to_string()
    } else {
        cleaned
    }
}
