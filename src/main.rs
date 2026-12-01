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

#[cfg(windows)]
fn disable_windows_background_throttling() {
    #[repr(C)]
    struct ProcessPowerThrottlingState {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessInformation(
            h_process: isize,
            process_information_class: i32,
            process_information: *const ProcessPowerThrottlingState,
            process_information_size: u32,
        ) -> i32;
    }
    const PROCESS_POWER_THROTTLING: i32 = 4;
    const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x1;
    let state = ProcessPowerThrottlingState {
        version: 1,
        control_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        state_mask: 0, // 0 = disable execution speed throttling in background
    };
    unsafe {
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            PROCESS_POWER_THROTTLING,
            &state,
            std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
        );
    }
}

fn main() -> eframe::Result {
    if crate::tray::try_activate_existing_instance() {
        return Ok(());
    }
    #[cfg(windows)]
    disable_windows_background_throttling();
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
