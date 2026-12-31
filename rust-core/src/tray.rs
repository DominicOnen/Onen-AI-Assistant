use anyhow::Result;
use tauri::{Manager, tray::TrayIconBuilder, menu::{Menu, MenuItem}, Emitter, image::Image};
use std::sync::Arc;

use crate::AppState;

pub struct TrayManager;

impl TrayManager {
    pub fn init(app: &tauri::AppHandle, state: Arc<AppState>) -> Result<()> {
        let show_item = MenuItem::with_id(app, "show", "Show Onen", true, None::<&str>)?;
        let listening_item = MenuItem::with_id(app, "toggle_listening", "Toggle Listening", true, None::<&str>)?;
        let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

        let menu = Menu::with_items(app, &[&show_item, &listening_item, &settings_item, &quit_item])?;

        let icon_bytes = include_bytes!("../assets/icon.png");
        let icon = Image::new(icon_bytes, 32, 32);

        TrayIconBuilder::new()
            .icon(icon)
            .menu(&menu)
            .on_menu_event(move |app, event| match event.id.as_ref() {
                "show" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
                "toggle_listening" => {
                    let _ = crate::audio::toggle_listening_global();
                }
                "settings" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                        let _ = window.emit("open-settings", ());
                    }
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, .. } = event {
                    let app = tray.app_handle();
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
            })
            .build(app)?;

        Ok(())
    }
}