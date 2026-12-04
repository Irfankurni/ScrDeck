#[cfg(feature = "gui")]
use crate::pairing::{generate_pairing_info_with_fingerprint, PairingInfo};
use crate::settings::HostSettings;
use crate::telemetry::TelemetryMetrics;
#[cfg(feature = "gui")]
use scrdeck_core::discovery::DeviceBrowser;
use scrdeck_core::discovery::DiscoveredHost;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
#[cfg(feature = "gui")]
use std::time::Duration;
use tokio::sync::RwLock;

/// Application state shared with Tauri frontend commands
pub struct AppState {
    pub settings: Arc<RwLock<HostSettings>>,
    pub port: u16,
    pub host_name: String,
    pub telemetry: Arc<RwLock<TelemetryMetrics>>,
    pub active_pin: Arc<RwLock<Option<String>>>,
    pub cert_fingerprint: Arc<RwLock<Option<String>>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DiscoveredDeviceDto {
    pub instance_name: String,
    pub host_name: String,
    pub port: u16,
    pub addresses: Vec<String>,
    pub device_name: String,
    pub os_type: String,
    pub version: String,
}

impl From<DiscoveredHost> for DiscoveredDeviceDto {
    fn from(h: DiscoveredHost) -> Self {
        Self {
            instance_name: h.instance_name,
            host_name: h.host_name,
            port: h.port,
            addresses: h.addresses.into_iter().map(|a| a.to_string()).collect(),
            device_name: h.device_name,
            os_type: h.os_type,
            version: h.version,
        }
    }
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn get_pairing_info_cmd(
    state: tauri::State<'_, AppState>,
) -> std::result::Result<PairingInfo, String> {
    let fp = state.cert_fingerprint.read().await.clone();
    let info = generate_pairing_info_with_fingerprint(state.port, &state.host_name, fp.as_deref());
    {
        let mut pin_guard = state.active_pin.write().await;
        *pin_guard = Some(info.pin.clone());
    }
    Ok(info)
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn get_settings_cmd(
    state: tauri::State<'_, AppState>,
) -> std::result::Result<HostSettings, String> {
    let settings = state.settings.read().await;
    Ok(settings.clone())
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn update_settings_cmd(
    mut new_settings: HostSettings,
    state: tauri::State<'_, AppState>,
) -> std::result::Result<(), String> {
    new_settings.sync_mode();
    let mut settings = state.settings.write().await;
    *settings = new_settings;
    tracing::info!("Updated host settings: {:?}", *settings);
    Ok(())
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn scan_discovered_devices_cmd() -> std::result::Result<Vec<DiscoveredDeviceDto>, String> {
    let browser = DeviceBrowser::start().map_err(|e| e.to_string())?;

    // Scan for active devices on LAN (up to 1200ms) with deduplication
    let mut devices: Vec<DiscoveredDeviceDto> = Vec::new();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(1200) {
        if let Ok(Some(dev)) = browser.recv_timeout(Duration::from_millis(100)) {
            let dto = DiscoveredDeviceDto::from(dev);
            if !devices.iter().any(|d| d.instance_name == dto.instance_name || (d.addresses == dto.addresses && d.port == dto.port)) {
                devices.push(dto);
            }
        }
    }
    let _ = browser.stop();
    Ok(devices)
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn toggle_input_only_cmd(
    enabled: bool,
    state: tauri::State<'_, AppState>,
) -> std::result::Result<(), String> {
    let mut settings = state.settings.write().await;
    if enabled {
        settings.set_display_mode(scrdeck_core::protocol::DisplayMode::InputOnly);
    } else if settings.display_mode == scrdeck_core::protocol::DisplayMode::InputOnly {
        settings.set_display_mode(scrdeck_core::protocol::DisplayMode::Extend);
    } else {
        settings.input_only = false;
    }
    tracing::info!("Input-Only mode set to: {enabled} (display_mode={:?})", settings.display_mode);
    Ok(())
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn toggle_clipboard_cmd(
    enabled: bool,
    state: tauri::State<'_, AppState>,
) -> std::result::Result<(), String> {
    let mut settings = state.settings.write().await;
    settings.clipboard_sync_enabled = enabled;
    tracing::info!("Clipboard sync enabled set to: {enabled}");
    Ok(())
}

#[cfg(feature = "gui")]
#[tauri::command]
pub async fn get_telemetry_cmd(
    state: tauri::State<'_, AppState>,
) -> std::result::Result<TelemetryMetrics, String> {
    let telem = state.telemetry.read().await;
    Ok(telem.clone())
}

#[cfg(feature = "gui")]
pub fn run_tauri_app(app_state: AppState) {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .setup(|app| {
            crate::tray::setup_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Keep streaming daemon alive in the system tray when closing the popover window
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_pairing_info_cmd,
            get_settings_cmd,
            update_settings_cmd,
            scan_discovered_devices_cmd,
            toggle_input_only_cmd,
            toggle_clipboard_cmd,
            get_telemetry_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
