#[cfg(feature = "gui")]
use tauri::{
    menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Runtime,
};

#[cfg(feature = "gui")]
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<TrayIcon<R>> {
    let status_item = MenuItemBuilder::with_id("status", "● Host Active: 0.0.0.0:7878")
        .enabled(false)
        .build(app)?;

    let toggle_host_item = MenuItemBuilder::with_id("toggle_host", "Stop Host Server").build(app)?;

    let pause_clipboard_item =
        CheckMenuItemBuilder::with_id("pause_clipboard", "Pause Clipboard Sync")
            .checked(false)
            .build(app)?;

    let input_only_item =
        CheckMenuItemBuilder::with_id("input_only", "Input-Only Mode (Display Off)")
            .checked(false)
            .build(app)?;

    let open_settings_item =
        MenuItemBuilder::with_id("open_settings", "Settings & Pairing QR...").build(app)?;

    let quit_item = MenuItemBuilder::with_id("quit", "Quit ScrDeck").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&status_item)
        .separator()
        .item(&toggle_host_item)
        .item(&pause_clipboard_item)
        .item(&input_only_item)
        .separator()
        .item(&open_settings_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let tray = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("ScrDeck Desktop Host")
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                "open_settings" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
                "toggle_host" => {
                    tracing::info!("Tray: Toggle Host requested");
                }
                "pause_clipboard" => {
                    tracing::info!("Tray: Toggle Clipboard Pause requested");
                }
                "input_only" => {
                    tracing::info!("Tray: Toggle Input-Only mode requested");
                }
                "quit" => {
                    tracing::info!("Tray: Quitting application");
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;

    Ok(tray)
}
