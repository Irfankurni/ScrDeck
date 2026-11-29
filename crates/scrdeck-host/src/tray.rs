#[cfg(feature = "gui")]
use scrdeck_core::protocol::DisplayMode;
#[cfg(feature = "gui")]
use tauri::{
    menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Runtime,
};

#[cfg(feature = "gui")]
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<TrayIcon<R>> {
    let state = app.state::<crate::app::AppState>();
    let status_text = format!("● Host Active: 0.0.0.0:{}", state.port);
    let (clip_paused_init, input_only_init) = tauri::async_runtime::block_on(async {
        let s = state.settings.read().await;
        (
            !s.clipboard_sync_enabled,
            s.input_only || s.display_mode == DisplayMode::InputOnly,
        )
    });

    let status_item = MenuItemBuilder::with_id("status", &status_text)
        .enabled(false)
        .build(app)?;

    let pause_clipboard_item =
        CheckMenuItemBuilder::with_id("pause_clipboard", "Pause Clipboard Sync")
            .checked(clip_paused_init)
            .build(app)?;

    let input_only_item =
        CheckMenuItemBuilder::with_id("input_only", "Input-Only Mode (Display Off)")
            .checked(input_only_init)
            .build(app)?;

    let open_settings_item =
        MenuItemBuilder::with_id("open_settings", "Settings & Pairing QR...").build(app)?;

    let quit_item = MenuItemBuilder::with_id("quit", "Quit ScrDeck").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&status_item)
        .separator()
        .item(&pause_clipboard_item)
        .item(&input_only_item)
        .separator()
        .item(&open_settings_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("ScrDeck Desktop Host");

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let pause_clip_ref = pause_clipboard_item.clone();
    let input_only_ref = input_only_item.clone();

    let tray = builder
        .on_menu_event(move |app, event| {
            let id = event.id().as_ref();
            match id {
                "open_settings" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
                "pause_clipboard" => {
                    let paused = pause_clip_ref.is_checked().unwrap_or(false);
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let st = handle.state::<crate::app::AppState>();
                        let mut guard = st.settings.write().await;
                        guard.clipboard_sync_enabled = !paused;
                        tracing::info!("Tray: clipboard_sync_enabled={}", guard.clipboard_sync_enabled);
                    });
                }
                "input_only" => {
                    let enabled = input_only_ref.is_checked().unwrap_or(false);
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let st = handle.state::<crate::app::AppState>();
                        let mut guard = st.settings.write().await;
                        if enabled {
                            guard.set_display_mode(DisplayMode::InputOnly);
                        } else if guard.display_mode == DisplayMode::InputOnly {
                            guard.set_display_mode(DisplayMode::Extend);
                        } else {
                            guard.input_only = false;
                        }
                        tracing::info!("Tray: display_mode={:?}", guard.display_mode);
                    });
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
