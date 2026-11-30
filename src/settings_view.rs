use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, FontId, Frame, Margin, Sense, Stroke, StrokeKind,
    TextEdit, Vec2,
};

use crate::config::{LocalStore, SyncState};
use crate::icons::{draw_section_icon, draw_sync_icon};
use crate::theme::{
    anim_hover, anim_press, apply_theme, lerp_color, AccentPreset, ThemeMode, ThemePalette,
};

pub enum SettingsAction {
    None,
    BackToDownloads,
    OpenBrowserExtensions,
    ClearDownloadList,
}

#[derive(Clone, Copy)]
enum FolderTarget {
    CacheDir,
    UserDataDir,
    DownloadDir,
    TempDir,
}

#[derive(Default)]
pub struct SettingsState {
    folder_rx: Option<Receiver<(FolderTarget, PathBuf)>>,
}

impl SettingsState {
    fn pick_folder(&mut self, target: FolderTarget, current: &str) {
        let initial = PathBuf::from(current);
        let (tx, rx) = mpsc::channel();
        self.folder_rx = Some(rx);
        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            if initial.exists() {
                dialog = dialog.set_directory(&initial);
            }
            if let Some(picked) = dialog.pick_folder() {
                let _ = tx.send((target, picked));
            }
        });
    }

    fn poll_folder_picker(&mut self, store: &mut LocalStore) {
        let Some(rx) = &self.folder_rx else {
            return;
        };
        match rx.try_recv() {
            Ok((target, path)) => {
                let path_str = path.to_string_lossy().into_owned();
                match target {
                    FolderTarget::CacheDir => {
                        store.settings.cache_dir = path_str.clone();
                        store.record_action(format!("[SETTINGS] Cache dir -> {path_str}"));
                    }
                    FolderTarget::UserDataDir => {
                        store.settings.user_data_dir = path_str.clone();
                        store.record_action(format!("[SETTINGS] User data dir -> {path_str}"));
                    }
                    FolderTarget::DownloadDir => {
                        store.settings.download_dir = path_str.clone();
                        store.record_action(format!("[SETTINGS] Download dir -> {path_str}"));
                    }
                    FolderTarget::TempDir => {
                        store.settings.temp_dir = path_str.clone();
                        store.record_action(format!("[SETTINGS] Temp dir -> {path_str}"));
                    }
                }
                store.mark_dirty();
                self.folder_rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.folder_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
}

fn themed_button(
    ui: &mut egui::Ui,
    label: &str,
    highlight: bool,
    p: &ThemePalette,
) -> egui::Response {
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let desired = Vec2::new(galley.size().x + 18.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
    let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
    let draw_rect = rect.shrink(prs_t * 1.0);

    let base_bg = if highlight { p.accent_soft } else { p.bg_toolbar };
    let bg = lerp_color(
        lerp_color(base_bg, p.bg_hover, hov_t),
        p.bg_active,
        prs_t,
    );
    let base_border = if highlight {
        p.accent_primary
    } else {
        p.border_subtle
    };
    let border = lerp_color(base_border, p.border_highlight, hov_t);

    ui.painter().rect_filled(draw_rect, CornerRadius::same(7), bg);
    ui.painter().rect_stroke(
        draw_rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    ui.painter().text(
        draw_rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if highlight {
            p.accent_primary
        } else {
            p.text_primary
        },
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn section_frame(
    ui: &mut egui::Ui,
    title: &str,
    icon_kind: u8,
    p: &ThemePalette,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    Frame::NONE
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                draw_section_icon(ui.painter(), ir.center(), icon_kind, p.accent_primary);
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(title)
                        .font(FontId::proportional(12.5))
                        .strong()
                        .color(p.accent_primary),
                );
            });
            ui.add_space(3.0);
            ui.separator();
            ui.add_space(5.0);
            add_contents(ui);
        });
}

enum PathRowResult {
    Unchanged,
    Edited,
    BrowseClicked,
}

fn path_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    p: &ThemePalette,
) -> PathRowResult {
    let mut result = PathRowResult::Unchanged;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(152.0, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(label)
                        .font(FontId::proportional(11.5))
                        .color(p.text_primary),
                );
            },
        );

        let browse_width = 76.0;
        let input_width = (ui.available_width() - browse_width - 10.0).max(120.0);

        Frame::NONE
            .fill(p.bg_window)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width((input_width - 16.0).max(80.0));
                let resp = ui.add(
                    TextEdit::singleline(value)
                        .frame(false)
                        .desired_width(ui.available_width())
                        .font(FontId::proportional(11.5))
                        .text_color(p.text_primary),
                );
                if resp.changed() {
                    result = PathRowResult::Edited;
                }
            });

        if themed_button(ui, "Browse...", false, p).clicked() {
            result = PathRowResult::BrowseClicked;
        }
    });
    result
}

pub fn render_settings_page(
    ui: &mut egui::Ui,
    store: &mut LocalStore,
    state: &mut SettingsState,
    p: &ThemePalette,
) -> SettingsAction {
    state.poll_folder_picker(store);

    let mut action = SettingsAction::None;
    let mut dirty = false;

    ui.horizontal(|ui| {
        if themed_button(ui, "< Back", false, p).clicked() {
            action = SettingsAction::BackToDownloads;
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Settings")
                .font(FontId::proportional(15.0))
                .strong()
                .color(p.text_primary),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (sync_rect, sync_resp) =
                ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            draw_sync_icon(ui, sync_rect.center(), store.sync_state, p);
            let tip = match store.sync_state {
                SyncState::Synced => "Local store synced",
                SyncState::Pending => "Syncing changes...",
                SyncState::Saving => "Saving to disk...",
                SyncState::Error => "Sync error",
            };
            sync_resp.on_hover_text(tip);
        });
    });

    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            section_frame(ui, "Appearance & Theme", 0, p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Theme:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    for mode in [ThemeMode::Dark, ThemeMode::Light] {
                        let selected = store.settings.theme_mode == mode;
                        if themed_button(ui, mode.label(), selected, p).clicked() && !selected {
                            store.settings.theme_mode = mode;
                            apply_theme(ui.ctx(), mode);
                            store.record_action(format!("[THEME] Switched to {}", mode.label()));
                            dirty = true;
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("Accent:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    for preset in AccentPreset::ALL {
                        let selected = store.settings.accent_preset == preset;
                        if themed_button(ui, preset.label(), selected, p).clicked() && !selected {
                            store.settings.accent_preset = preset;
                            store.record_action(format!("[THEME] Accent -> {}", preset.label()));
                            dirty = true;
                        }
                    }
                });
                if ui
                    .checkbox(
                        &mut store.settings.colored_toolbar,
                        egui::RichText::new("Highlight key toolbar buttons (New Download, Resume, Settings)")
                            .font(FontId::proportional(11.5))
                            .color(p.text_primary),
                    )
                    .changed()
                {
                    dirty = true;
                }
            });

            section_frame(ui, "Storage, Cache & Local Sync", 1, p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;

                match path_row(ui, "Download Folder:", &mut store.settings.download_dir, p) {
                    PathRowResult::Edited => dirty = true,
                    PathRowResult::BrowseClicked => {
                        let current = store.settings.download_dir.clone();
                        state.pick_folder(FolderTarget::DownloadDir, &current);
                    }
                    PathRowResult::Unchanged => {}
                }
                match path_row(ui, "Temp / Chunks Dir:", &mut store.settings.temp_dir, p) {
                    PathRowResult::Edited => dirty = true,
                    PathRowResult::BrowseClicked => {
                        let current = store.settings.temp_dir.clone();
                        state.pick_folder(FolderTarget::TempDir, &current);
                    }
                    PathRowResult::Unchanged => {}
                }
                match path_row(ui, "Cache Directory:", &mut store.settings.cache_dir, p) {
                    PathRowResult::Edited => dirty = true,
                    PathRowResult::BrowseClicked => {
                        let current = store.settings.cache_dir.clone();
                        state.pick_folder(FolderTarget::CacheDir, &current);
                    }
                    PathRowResult::Unchanged => {}
                }
                match path_row(ui, "User Data Dir:", &mut store.settings.user_data_dir, p) {
                    PathRowResult::Edited => dirty = true,
                    PathRowResult::BrowseClicked => {
                        let current = store.settings.user_data_dir.clone();
                        state.pick_folder(FolderTarget::UserDataDir, &current);
                    }
                    PathRowResult::Unchanged => {}
                }

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Debounce (ms):")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(egui::Slider::new(&mut store.settings.sync_debounce_ms, 50..=2000))
                        .changed()
                    {
                        dirty = true;
                    }
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("Max Cache (MB):")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(egui::Slider::new(&mut store.settings.max_cache_mb, 64..=4096))
                        .changed()
                    {
                        dirty = true;
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    if themed_button(ui, "Flush Sync", true, p).clicked() {
                        store.flush_now();
                        store.record_action("[SYNC] Manual flush to local store");
                    }
                    if themed_button(ui, "Clear Cache", false, p).clicked() {
                        store.clear_cache();
                        store.record_action("[CACHE] Cache directory cleared");
                    }
                    if themed_button(ui, "Clear Temp Folder", false, p).clicked() {
                        store.clear_temp();
                        store.record_action("[TEMP] Temporary folder cleared");
                    }
                    if themed_button(ui, "Clear Download List", false, p).clicked() {
                        action = SettingsAction::ClearDownloadList;
                    }
                    let kb = store.cache_bytes as f64 / 1024.0;
                    ui.label(
                        egui::RichText::new(format!("Cache: {kb:.1} KB"))
                            .font(FontId::proportional(11.0))
                            .color(p.text_muted),
                    );
                });

                if let Some(err) = &store.last_error {
                    ui.label(
                        egui::RichText::new(format!("Error: {err}"))
                            .font(FontId::proportional(11.5))
                            .color(p.status_err),
                    );
                }
            });

            section_frame(ui, "Downloads & Concurrency", 2, p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Max Concurrent:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(egui::Slider::new(
                            &mut store.settings.max_concurrent_downloads,
                            1..=16,
                        ))
                        .changed()
                    {
                        dirty = true;
                    }
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("Segments:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(egui::Slider::new(
                            &mut store.settings.segments_per_download,
                            1..=32,
                        ))
                        .changed()
                    {
                        dirty = true;
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(
                            &mut store.settings.auto_categorize,
                            egui::RichText::new("Auto-categorize downloads")
                                .font(FontId::proportional(11.5))
                                .color(p.text_primary),
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                    if ui
                        .checkbox(
                            &mut store.settings.local_first_sync,
                            egui::RichText::new("Local-first instant sync")
                                .font(FontId::proportional(11.5))
                                .color(p.text_primary),
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                });
            });

            section_frame(ui, "Browser Extensions & Privacy", 3, p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal_wrapped(|ui| {
                    let mut net_allowed = store.settings.internet_access_granted.unwrap_or(false);
                    if ui
                        .checkbox(
                            &mut net_allowed,
                            egui::RichText::new("Allow Internet Access")
                                .font(FontId::proportional(11.5))
                                .color(p.text_primary),
                        )
                        .changed()
                    {
                        store.settings.internet_access_granted = Some(net_allowed);
                        dirty = true;
                    }
                    if ui
                        .checkbox(
                            &mut store.settings.remember_last_category,
                            egui::RichText::new("Remember last category")
                                .font(FontId::proportional(11.5))
                                .color(p.text_primary),
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                    if ui
                        .checkbox(
                            &mut store.settings.persist_action_history,
                            egui::RichText::new("Persist history")
                                .font(FontId::proportional(11.5))
                                .color(p.text_primary),
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                });
                ui.horizontal(|ui| {
                    if themed_button(ui, "Browser Extensions Setup", true, p).clicked() {
                        action = SettingsAction::OpenBrowserExtensions;
                    }
                    if themed_button(ui, "Reset Defaults", false, p).clicked() {
                        store.reset_defaults();
                        apply_theme(ui.ctx(), store.settings.theme_mode);
                        store.record_action("[SETTINGS] Reset to defaults");
                    }
                });
            });
        });

    if dirty {
        store.mark_dirty();
    }

    action
}
