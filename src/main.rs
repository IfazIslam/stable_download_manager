#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bridge;
mod browser_view;
mod config;
mod downloader;
mod icons;
mod settings_view;
mod theme;
mod tray;

use eframe::egui;

use crate::app::DownloadManagerApp;
use crate::config::LocalStore;
use crate::theme::apply_theme;

fn main() -> eframe::Result {
    if crate::tray::try_activate_existing_instance() {
        return Ok(());
    }
    let store = LocalStore::load();
    let initial_theme = store.settings.theme_mode;

    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon64.rgba").to_vec(),
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Stable Download Manager")
            .with_icon(icon)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_inner_size([1060.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Stable Download Manager",
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx, initial_theme);
            Ok(Box::new(DownloadManagerApp::new(store, cc.egui_ctx.clone())))
        }),
    )
}
