use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Sense,
    Stroke, TextEdit, Vec2,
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

fn preset_swatch_color(preset: AccentPreset, mode: ThemeMode, custom_rgb: [u8; 3]) -> Color32 {
    let resolved = mode.resolve();
    match (preset, resolved) {
        (AccentPreset::Blue, ThemeMode::Dark | ThemeMode::System) => Color32::from_rgb(168, 199, 250),
        (AccentPreset::Blue, ThemeMode::Light) => Color32::from_rgb(11, 87, 208),
        (AccentPreset::Teal, ThemeMode::Dark | ThemeMode::System) => Color32::from_rgb(128, 218, 228),
        (AccentPreset::Teal, ThemeMode::Light) => Color32::from_rgb(0, 104, 116),
        (AccentPreset::Emerald, ThemeMode::Dark | ThemeMode::System) => Color32::from_rgb(129, 224, 168),
        (AccentPreset::Emerald, ThemeMode::Light) => Color32::from_rgb(20, 108, 46),
        (AccentPreset::Amber, ThemeMode::Dark | ThemeMode::System) => Color32::from_rgb(248, 200, 100),
        (AccentPreset::Amber, ThemeMode::Light) => Color32::from_rgb(176, 96, 0),
        (AccentPreset::Violet, ThemeMode::Dark | ThemeMode::System) => Color32::from_rgb(208, 188, 255),
        (AccentPreset::Violet, ThemeMode::Light) => Color32::from_rgb(103, 80, 164),
        (AccentPreset::Custom, _) => Color32::from_rgb(custom_rgb[0], custom_rgb[1], custom_rgb[2]),
    }
}

fn accent_swatch_pill(
    ui: &mut egui::Ui,
    preset: AccentPreset,
    custom_rgb: [u8; 3],
    selected: bool,
    p: &ThemePalette,
) -> egui::Response {
    let swatch = preset_swatch_color(preset, p.mode, custom_rgb);
    let label = preset.label();
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let desired = Vec2::new(galley.size().x + 34.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let hov = anim_hover(ui.ctx(), resp.id, resp.hovered());
    let prs = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
    let r = rect.shrink(prs * 1.0);

    let bg = if selected {
        p.bg_active
    } else {
        lerp_color(p.bg_toolbar, p.bg_hover, hov)
    };
    ui.painter().rect_filled(r, CornerRadius::same(14), bg);

    let dot_c = Pos2::new(r.left() + 13.0, r.center().y);
    ui.painter().circle_filled(dot_c, 5.5, swatch);
    if selected {
        ui.painter()
            .circle_stroke(dot_c, 7.2, Stroke::new(1.2_f32, swatch));
    }
    ui.painter().text(
        Pos2::new(dot_c.x + 11.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        if selected { p.text_primary } else { p.text_muted },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn draw_back_arrow(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.7_f32, color);
    painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], s);
    painter.line_segment(
        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x - 0.5, c.y - 4.2)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x - 0.5, c.y + 4.2)],
        s,
    );
}

fn draw_mode_glyph(painter: &egui::Painter, c: Pos2, is_dark: bool, color: Color32) {
    if is_dark {
        painter.circle_filled(c, 5.0, color);
        painter.circle_filled(
            Pos2::new(c.x + 2.6, c.y - 2.0),
            4.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        );
    } else {
        painter.circle_stroke(c, 3.2, Stroke::new(1.4_f32, color));
        for i in 0..8 {
            let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
            let p1 = Pos2::new(c.x + ang.cos() * 4.8, c.y + ang.sin() * 4.8);
            let p2 = Pos2::new(c.x + ang.cos() * 6.4, c.y + ang.sin() * 6.4);
            painter.line_segment([p1, p2], Stroke::new(1.2_f32, color));
        }
    }
}

fn back_button(ui: &mut egui::Ui, p: &ThemePalette) -> egui::Response {
    let desired = Vec2::new(86.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hov = anim_hover(ui.ctx(), resp.id, resp.hovered());
    let prs = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
    let r = rect.shrink(prs * 1.0);

    let bg = lerp_color(p.bg_surface, p.bg_hover, hov);
    let fg = lerp_color(p.text_primary, p.accent_primary, hov * 0.8);

    ui.painter().rect_filled(r, CornerRadius::same(15), bg);
    draw_back_arrow(ui.painter(), Pos2::new(r.left() + 17.0, r.center().y), fg);
    ui.painter().text(
        Pos2::new(r.left() + 30.0, r.center().y),
        Align2::LEFT_CENTER,
        "Back",
        FontId::proportional(12.0),
        fg,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn themed_button(
    ui: &mut egui::Ui,
    label: &str,
    highlight: bool,
    danger: bool,
    p: &ThemePalette,
) -> egui::Response {
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let desired = Vec2::new(galley.size().x + 22.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
    let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
    let draw_rect = rect.shrink(prs_t * 1.0);

    let (base_bg, fg) = if danger {
        (
            Color32::from_rgba_unmultiplied(p.status_err.r(), p.status_err.g(), p.status_err.b(), 26),
            p.status_err,
        )
    } else if highlight {
        (p.accent_soft, p.accent_primary)
    } else {
        (p.bg_toolbar, p.text_primary)
    };

    let bg = lerp_color(lerp_color(base_bg, p.bg_hover, hov_t), p.bg_active, prs_t);

    ui.painter().rect_filled(draw_rect, CornerRadius::same(14), bg);
    ui.painter()
        .text(draw_rect.center(), Align2::CENTER_CENTER, label, font, fg);

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn modern_toggle(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut bool,
    title: &str,
    subtitle: &str,
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    let (row_rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let hov = anim_hover(ui.ctx(), ui.id().with(("tog_row", id_salt)), resp.hovered());

    if hov > 0.01 {
        ui.painter().rect_filled(
            row_rect,
            CornerRadius::same(8),
            lerp_color(Color32::TRANSPARENT, p.bg_hover, hov * 0.45),
        );
    }

    ui.painter().text(
        Pos2::new(row_rect.left() + 6.0, row_rect.top() + 9.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(11.5),
        p.text_primary,
    );
    ui.painter().text(
        Pos2::new(row_rect.left() + 6.0, row_rect.top() + 23.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(10.0),
        p.text_muted,
    );

    let track_size = Vec2::new(36.0, 18.0);
    let track_rect = Rect::from_center_size(
        Pos2::new(row_rect.right() - 24.0, row_rect.center().y),
        track_size,
    );
    let anim_t = ui.ctx().animate_bool(ui.id().with(("tog", id_salt)), *value);

    let track_bg = lerp_color(p.progress_track, p.accent_primary, anim_t);
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(9), track_bg);

    let thumb_x = track_rect.left() + 9.0 + anim_t * (track_size.x - 18.0);
    let thumb_col = if *value {
        if p.mode == ThemeMode::Dark {
            Color32::from_rgb(16, 22, 34)
        } else {
            Color32::WHITE
        }
    } else {
        p.text_muted
    };
    ui.painter()
        .circle_filled(Pos2::new(thumb_x, track_rect.center().y), 6.2, thumb_col);

    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *value = !*value;
        changed = true;
    }
    changed
}

fn modern_slider_usize(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut usize,
    range: RangeInclusive<usize>,
    unit: &str,
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    let min = *range.start() as f32;
    let max = (*range.end() as f32).max(min + 1.0);
    let mut frac = ((*value as f32 - min) / (max - min)).clamp(0.0, 1.0);

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(FontId::proportional(11.5))
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let badge = format!("{} {unit}", *value);
                let font = FontId::proportional(11.0);
                let g = ui
                    .painter()
                    .layout_no_wrap(badge.clone(), font.clone(), p.accent_primary);
                let (br, _) = ui.allocate_exact_size(
                    Vec2::new(g.size().x + 14.0, 20.0),
                    Sense::hover(),
                );
                ui.painter()
                    .rect_filled(br, CornerRadius::same(6), p.accent_soft);
                ui.painter()
                    .text(br.center(), Align2::CENTER_CENTER, badge, font, p.accent_primary);
            });
        });

        let bar_w = ui.available_width();
        let (hit_rect, resp) =
            ui.allocate_exact_size(Vec2::new(bar_w, 22.0), Sense::click_and_drag());
        let hov = anim_hover(ui.ctx(), ui.id().with(("sld_h", id_salt)), resp.hovered());

        if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let pad = 7.0;
                let usable = (hit_rect.width() - pad * 2.0).max(1.0);
                let new_frac = ((pos.x - (hit_rect.left() + pad)) / usable).clamp(0.0, 1.0);
                let new_val = (min + new_frac * (max - min)).round() as usize;
                let clamped = new_val.clamp(*range.start(), *range.end());
                if clamped != *value {
                    *value = clamped;
                    changed = true;
                }
                frac = ((*value as f32 - min) / (max - min)).clamp(0.0, 1.0);
            }
        }

        let pad = 7.0;
        let track_rect = Rect::from_min_max(
            Pos2::new(hit_rect.left() + pad, hit_rect.center().y - 3.0),
            Pos2::new(hit_rect.right() - pad, hit_rect.center().y + 3.0),
        );
        ui.painter()
            .rect_filled(track_rect, CornerRadius::same(3), p.progress_track);

        let fill_right = track_rect.left() + track_rect.width() * frac;
        let fill_rect = Rect::from_min_max(
            track_rect.min,
            Pos2::new(fill_right.max(track_rect.left()), track_rect.max.y),
        );
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same(3), p.accent_primary);

        let thumb_c = Pos2::new(fill_right, hit_rect.center().y);
        let thumb_r = 6.5 + hov * 1.2;
        ui.painter()
            .circle_filled(thumb_c, thumb_r + 2.0, p.accent_soft);
        ui.painter()
            .circle_filled(thumb_c, thumb_r, Color32::WHITE);
        ui.painter().circle_stroke(
            thumb_c,
            thumb_r,
            Stroke::new(1.8_f32, p.accent_primary),
        );

        let cursor = if resp.dragged() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        };
        resp.on_hover_cursor(cursor);
    });

    changed
}

fn modern_slider_u32(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut u32,
    range: RangeInclusive<u32>,
    unit: &str,
    p: &ThemePalette,
) -> bool {
    let mut tmp = *value as usize;
    let r = (*range.start() as usize)..=(*range.end() as usize);
    let changed = modern_slider_usize(ui, id_salt, label, &mut tmp, r, unit, p);
    if changed {
        *value = tmp as u32;
    }
    changed
}

fn modern_slider_u64(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut u64,
    range: RangeInclusive<u64>,
    unit: &str,
    p: &ThemePalette,
) -> bool {
    let mut tmp = *value as usize;
    let r = (*range.start() as usize)..=(*range.end() as usize);
    let changed = modern_slider_usize(ui, id_salt, label, &mut tmp, r, unit, p);
    if changed {
        *value = tmp as u64;
    }
    changed
}

fn section_card(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    icon_kind: u8,
    p: &ThemePalette,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    Frame::NONE
        .fill(p.bg_surface)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (badge_r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                ui.painter()
                    .rect_filled(badge_r, CornerRadius::same(8), p.accent_soft);
                draw_section_icon(ui.painter(), badge_r.center(), icon_kind, p.accent_primary);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        egui::RichText::new(title)
                            .font(FontId::proportional(12.5))
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.label(
                        egui::RichText::new(subtitle)
                            .font(FontId::proportional(10.5))
                            .color(p.text_muted),
                    );
                });
            });
            ui.add_space(7.0);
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
    let total_w = ui.available_width();
    let label_w = 136.0_f32;
    let browse_w = 74.0_f32;
    let box_w = (total_w - label_w - browse_w - 18.0).max(140.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(
            Vec2::new(label_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(label)
                        .font(FontId::proportional(11.5))
                        .color(p.text_muted),
                );
            },
        );

        ui.allocate_ui_with_layout(
            Vec2::new(box_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                Frame::NONE
                    .fill(p.bg_toolbar)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width((box_w - 20.0).max(80.0));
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
            },
        );

        if themed_button(ui, "Browse", false, false, p).clicked() {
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
        if back_button(ui, p).clicked() {
            action = SettingsAction::BackToDownloads;
        }
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new("Settings")
                    .font(FontId::proportional(16.0))
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(
                egui::RichText::new("Appearance, storage paths, download engine, and privacy")
                    .font(FontId::proportional(11.0))
                    .color(p.text_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sync_label = match store.sync_state {
                SyncState::Synced => "Synced",
                SyncState::Pending => "Pending",
                SyncState::Saving => "Saving",
                SyncState::Error => "Sync Error",
            };
            Frame::NONE
                .fill(p.bg_surface)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (sync_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        draw_sync_icon(ui, sync_rect.center(), store.sync_state, p);
                        ui.label(
                            egui::RichText::new(sync_label)
                                .font(FontId::proportional(11.0))
                                .color(p.text_muted),
                        );
                    });
                });
        });
    });

    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;

            section_card(
                ui,
                "Appearance & Theme",
                "Switch between Google Material Dark and Light themes",
                0,
                p,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 7.0;
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(82.0, 30.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("Theme Mode")
                                        .font(FontId::proportional(11.5))
                                        .color(p.text_muted),
                                );
                            },
                        );
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
                            let selected = store.settings.theme_mode == mode;
                            let desired = Vec2::new(92.0, 30.0);
                            let (r, resp) = ui.allocate_exact_size(desired, Sense::click());
                            let hov = anim_hover(ui.ctx(), resp.id, resp.hovered());
                            let bg = if selected {
                                p.bg_active
                            } else {
                                lerp_color(p.bg_toolbar, p.bg_hover, hov)
                            };
                            let fg = if selected {
                                p.accent_primary
                            } else {
                                p.text_primary
                            };
                            ui.painter().rect_filled(r, CornerRadius::same(15), bg);
                            draw_mode_glyph(
                                ui.painter(),
                                Pos2::new(r.left() + 18.0, r.center().y),
                                mode.resolve() == ThemeMode::Dark,
                                fg,
                            );
                            ui.painter().text(
                                Pos2::new(r.left() + 34.0, r.center().y),
                                Align2::LEFT_CENTER,
                                mode.label(),
                                FontId::proportional(12.0),
                                fg,
                            );
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                                && !selected
                            {
                                store.settings.theme_mode = mode;
                                apply_theme(ui.ctx(), mode);
                                store.record_action(format!("[THEME] Switched to {}", mode.label()));
                                dirty = true;
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(82.0, 28.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("Accent Color")
                                        .font(FontId::proportional(11.5))
                                        .color(p.text_muted),
                                );
                            },
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for preset in AccentPreset::ALL {
                                let selected = store.settings.accent_preset == preset;
                                if accent_swatch_pill(
                                    ui,
                                    preset,
                                    store.settings.custom_accent_rgb,
                                    selected,
                                    p,
                                )
                                .clicked()
                                    && !selected
                                {
                                    store.settings.accent_preset = preset;
                                    store.record_action(format!(
                                        "[THEME] Accent -> {}",
                                        preset.label()
                                    ));
                                    dirty = true;
                                }
                            }
                            if store.settings.accent_preset == AccentPreset::Custom {
                                let (sw_r, sw_resp) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                                let sw_col = Color32::from_rgb(
                                    store.settings.custom_accent_rgb[0],
                                    store.settings.custom_accent_rgb[1],
                                    store.settings.custom_accent_rgb[2],
                                );
                                ui.painter().circle_filled(sw_r.center(), 12.0, sw_col);
                                ui.painter().circle_stroke(
                                    sw_r.center(),
                                    13.0,
                                    Stroke::new(1.5_f32, p.text_primary),
                                );
                                let pop_id = ui.make_persistent_id("custom_accent_pop");
                                let sw_resp = sw_resp.on_hover_cursor(CursorIcon::PointingHand);
                                if sw_resp.clicked() {
                                    ui.memory_mut(|m| m.toggle_popup(pop_id));
                                }
                                egui::popup_below_widget(
                                    ui,
                                    pop_id,
                                    &sw_resp,
                                    egui::PopupCloseBehavior::CloseOnClickOutside,
                                    |ui| {
                                        ui.set_min_width(210.0);
                                        let mut picker_col = sw_col;
                                        if egui::color_picker::color_picker_color32(
                                            ui,
                                            &mut picker_col,
                                            egui::color_picker::Alpha::Opaque,
                                        ) {
                                            store.settings.custom_accent_rgb = [
                                                picker_col.r(),
                                                picker_col.g(),
                                                picker_col.b(),
                                            ];
                                            dirty = true;
                                        }
                                        let mut rgb = store.settings.custom_accent_rgb;
                                        let mut changed = false;
                                        for (idx, ch) in ["R", "G", "B"].into_iter().enumerate() {
                                            ui.horizontal(|ui| {
                                                ui.label(ch);
                                                let mut v = rgb[idx] as u32;
                                                if ui
                                                    .add(egui::Slider::new(&mut v, 0..=255))
                                                    .changed()
                                                {
                                                    rgb[idx] = v as u8;
                                                    changed = true;
                                                }
                                            });
                                        }
                                        if changed {
                                            store.settings.custom_accent_rgb = rgb;
                                            dirty = true;
                                        }
                                    },
                                );
                            }
                        });
                    });

                    if modern_toggle(
                        ui,
                        "colored_toolbar",
                        &mut store.settings.colored_toolbar,
                        "Highlight primary toolbar buttons",
                        "Accent-tint New Download, Resume, and Settings buttons in the main bar",
                        p,
                    ) {
                        dirty = true;
                    }
                },
            );

            section_card(
                ui,
                "Downloads & Concurrency",
                "Tune parallel connections, chunking, and automatic file sorting",
                2,
                p,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.columns(2, |cols| {
                        if modern_slider_u32(
                            &mut cols[0],
                            "max_concurrent",
                            "Max Concurrent Downloads",
                            &mut store.settings.max_concurrent_downloads,
                            1..=16,
                            "tasks",
                            p,
                        ) {
                            dirty = true;
                        }
                        if modern_slider_u32(
                            &mut cols[1],
                            "segments",
                            "Segments per Download",
                            &mut store.settings.segments_per_download,
                            1..=32,
                            "parts",
                            p,
                        ) {
                            dirty = true;
                        }
                    });
                    if modern_toggle(
                        ui,
                        "auto_cat",
                        &mut store.settings.auto_categorize,
                        "Auto-categorize downloads",
                        "Sort completed files into Videos, Music, Archives, Documents, and Programs",
                        p,
                    ) {
                        dirty = true;
                    }
                    if modern_toggle(
                        ui,
                        "local_first",
                        &mut store.settings.local_first_sync,
                        "Local-first instant sync",
                        "Persist download state and queue progress immediately to local storage",
                        p,
                    ) {
                        dirty = true;
                    }

                    if modern_toggle(
                        ui,
                        "speed_limit_en",
                        &mut store.settings.speed_limit_enabled,
                        "Enable Download Speed Limit",
                        "Cap maximum download bandwidth in MB/s or Mbps",
                        p,
                    ) {
                        if store.settings.speed_limit_enabled && store.settings.speed_limit_value == 0 {
                            store.settings.speed_limit_value = 10;
                        }
                        dirty = true;
                    }

                    ui.horizontal(|ui| {
                        let unit = if store.settings.speed_limit_mbps {
                            "Mbps"
                        } else {
                            "MB/s"
                        };
                        ui.allocate_ui_with_layout(
                            Vec2::new((ui.available_width() - 150.0).max(200.0), 42.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                if modern_slider_u32(
                                    ui,
                                    "speed_limit",
                                    "Speed Limit Cap",
                                    &mut store.settings.speed_limit_value,
                                    1..=200,
                                    unit,
                                    p,
                                ) {
                                    store.settings.speed_limit_enabled = true;
                                    dirty = true;
                                }
                            },
                        );
                        ui.add_space(10.0);
                        if themed_button(
                            ui,
                            "MB/s",
                            !store.settings.speed_limit_mbps,
                            false,
                            p,
                        )
                        .clicked()
                            && store.settings.speed_limit_mbps
                        {
                            store.settings.speed_limit_mbps = false;
                            dirty = true;
                        }
                        if themed_button(
                            ui,
                            "Mbps",
                            store.settings.speed_limit_mbps,
                            false,
                            p,
                        )
                        .clicked()
                            && !store.settings.speed_limit_mbps
                        {
                            store.settings.speed_limit_mbps = true;
                            dirty = true;
                        }
                    });

                    if modern_toggle(
                        ui,
                        "shutdown_on_finish",
                        &mut store.settings.shutdown_on_finish,
                        "Turn off Windows automatically when downloads finish",
                        "Shuts down PC once all active downloads complete (may ask admin permission)",
                        p,
                    ) {
                        if store.settings.shutdown_on_finish {
                            crate::downloader::prompt_admin_permission_if_needed();
                        }
                        dirty = true;
                    }
                },
            );

            section_card(
                ui,
                "Storage, Cache & Paths",
                "Manage output folders, temporary chunk storage, and local cache limits",
                1,
                p,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;

                    match path_row(ui, "Download Folder", &mut store.settings.download_dir, p) {
                        PathRowResult::Edited => dirty = true,
                        PathRowResult::BrowseClicked => {
                            let current = store.settings.download_dir.clone();
                            state.pick_folder(FolderTarget::DownloadDir, &current);
                        }
                        PathRowResult::Unchanged => {}
                    }
                    match path_row(ui, "Temp / Chunks Dir", &mut store.settings.temp_dir, p) {
                        PathRowResult::Edited => dirty = true,
                        PathRowResult::BrowseClicked => {
                            let current = store.settings.temp_dir.clone();
                            state.pick_folder(FolderTarget::TempDir, &current);
                        }
                        PathRowResult::Unchanged => {}
                    }
                    match path_row(ui, "Cache Directory", &mut store.settings.cache_dir, p) {
                        PathRowResult::Edited => dirty = true,
                        PathRowResult::BrowseClicked => {
                            let current = store.settings.cache_dir.clone();
                            state.pick_folder(FolderTarget::CacheDir, &current);
                        }
                        PathRowResult::Unchanged => {}
                    }
                    match path_row(ui, "User Data Dir", &mut store.settings.user_data_dir, p) {
                        PathRowResult::Edited => dirty = true,
                        PathRowResult::BrowseClicked => {
                            let current = store.settings.user_data_dir.clone();
                            state.pick_folder(FolderTarget::UserDataDir, &current);
                        }
                        PathRowResult::Unchanged => {}
                    }

                    ui.add_space(2.0);
                    ui.columns(2, |cols| {
                        if modern_slider_u64(
                            &mut cols[0],
                            "sync_debounce",
                            "Sync Debounce",
                            &mut store.settings.sync_debounce_ms,
                            50..=2000,
                            "ms",
                            p,
                        ) {
                            dirty = true;
                        }
                        if modern_slider_u32(
                            &mut cols[1],
                            "max_cache",
                            "Max Cache Size",
                            &mut store.settings.max_cache_mb,
                            64..=4096,
                            "MB",
                            p,
                        ) {
                            dirty = true;
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        if themed_button(ui, "Flush Sync", true, false, p).clicked() {
                            store.flush_now();
                            store.record_action("[SYNC] Manual flush to local store");
                        }
                        if themed_button(ui, "Clear Cache", false, false, p).clicked() {
                            store.clear_cache();
                            store.record_action("[CACHE] Cache directory cleared");
                        }
                        if themed_button(ui, "Clear Temp", false, false, p).clicked() {
                            store.clear_temp();
                            store.record_action("[TEMP] Temporary folder cleared");
                        }
                        if themed_button(ui, "Clear Download List", false, true, p).clicked() {
                            action = SettingsAction::ClearDownloadList;
                        }
                        let mb = store.cache_bytes as f64 / (1024.0 * 1024.0);
                        ui.label(
                            egui::RichText::new(format!("Used: {mb:.2} MB"))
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
                },
            );

            section_card(
                ui,
                "Browser Extensions & Privacy",
                "Control network permissions, extension bridge, and saved preferences",
                3,
                p,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let mut net_allowed = store.settings.internet_access_granted.unwrap_or(false);
                    if modern_toggle(
                        ui,
                        "net_access",
                        &mut net_allowed,
                        "Allow Internet Access",
                        "Permit downloading files, analyzing links, and checking for app updates",
                        p,
                    ) {
                        store.settings.internet_access_granted = Some(net_allowed);
                        dirty = true;
                    }
                    if modern_toggle(
                        ui,
                        "remember_cat",
                        &mut store.settings.remember_last_category,
                        "Remember last selected category",
                        "Restore your active sidebar filter when reopening Stable Download Manager",
                        p,
                    ) {
                        dirty = true;
                    }
                    if modern_toggle(
                        ui,
                        "persist_hist",
                        &mut store.settings.persist_action_history,
                        "Persist action history",
                        "Keep activity log entries in local storage across restarts",
                        p,
                    ) {
                        dirty = true;
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if themed_button(ui, "Browser Extensions Setup", true, false, p).clicked()
                        {
                            action = SettingsAction::OpenBrowserExtensions;
                        }
                        if themed_button(ui, "Reset Defaults", false, true, p).clicked() {
                            store.reset_defaults();
                            apply_theme(ui.ctx(), store.settings.theme_mode);
                            store.record_action("[SETTINGS] Reset to defaults");
                        }
                    });
                },
            );

            section_card(
                ui,
                "Personal Dataset & Local Database",
                "Live local JSON store summary and persisted download/activity records",
                4,
                p,
                |ui| {
                    let dl_count = store.user_data.downloads.len();
                    let hist_count = store.user_data.action_history.len();
                    let cache_mb = store.cache_bytes as f64 / (1024.0 * 1024.0);
                    let sync_txt = match store.sync_state {
                        SyncState::Synced => "Synced",
                        SyncState::Pending => "Pending",
                        SyncState::Saving => "Saving",
                        SyncState::Error => "Error",
                    };
                    ui.columns(4, |cols| {
                        for (idx, (lbl, val)) in [
                            ("Downloads", format!("{dl_count}")),
                            ("History Events", format!("{hist_count}")),
                            ("Cache Used", format!("{cache_mb:.2} MB")),
                            ("Store State", sync_txt.to_owned()),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            Frame::NONE
                                .fill(p.bg_toolbar)
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(&mut cols[idx], |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        egui::RichText::new(lbl)
                                            .font(FontId::proportional(10.0))
                                            .color(p.text_muted),
                                    );
                                    ui.label(
                                        egui::RichText::new(val)
                                            .font(FontId::proportional(13.0))
                                            .strong()
                                            .color(p.accent_primary),
                                    );
                                });
                        }
                    });
                },
            );
        });

    if dirty {
        store.mark_dirty();
    }

    action
}
