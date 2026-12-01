use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, FontId, Frame, Margin, Pos2, Sense, Stroke, StrokeKind,
    TextEdit, Vec2,
};

use crate::bridge::{
    detect_default_browser, install_extension_for_browser, locate_extensions_dir, BrowserKind,
};
use crate::config::LocalStore;
use crate::downloader::open_download_folder;
use crate::icons::draw_browser_icon;
use crate::theme::{anim_hover, anim_press, lerp_color, ThemePalette};

pub enum BrowserViewAction {
    None,
    BackToDownloads,
}

#[derive(Default)]
pub struct BrowserViewState {
    pub status_message: Option<(String, bool)>,
    pub detected_browser: Option<BrowserKind>,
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
    is_firefox: Option<bool>,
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
                if let Some(ff) = is_firefox {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    draw_browser_icon(ui.painter(), icon_rect.center(), ff, p.accent_primary);
                } else {
                    // Animated pulsing live bridge indicator
                    let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    let pulse = (ui.input(|i| i.time * 3.2).sin() * 0.5 + 0.5) as f32;
                    ui.painter()
                        .circle_filled(dot_r.center(), 3.2 + pulse * 1.4, p.status_ok);
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(32));
                }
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

pub fn render_browser_extensions_page(
    ui: &mut egui::Ui,
    store: &mut LocalStore,
    state: &mut BrowserViewState,
    p: &ThemePalette,
) -> BrowserViewAction {
    let mut action = BrowserViewAction::None;
    let mut dirty = false;

    ui.horizontal(|ui| {
        if themed_button(ui, "< Back", false, p).clicked() {
            action = BrowserViewAction::BackToDownloads;
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Browser Extensions & Capture")
                .font(FontId::proportional(15.0))
                .strong()
                .color(p.text_primary),
        );
    });

    ui.add_space(8.0);

    if let Some((msg, is_err)) = &state.status_message {
        let color = if *is_err { p.status_err } else { p.status_ok };
        Frame::NONE
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, color))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(msg)
                        .font(FontId::proportional(11.5))
                        .color(color),
                );
            });
        ui.add_space(6.0);
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            let detected = *state
                .detected_browser
                .get_or_insert_with(detect_default_browser);
            let engine_label = if detected.is_firefox_engine() {
                "Firefox / Gecko Engine"
            } else if detected == BrowserKind::Default {
                "System Default"
            } else {
                "Chromium Engine"
            };

            section_frame(
                ui,
                &format!("Quick Auto-Install ({} · {engine_label})", detected.label()),
                Some(detected.is_firefox_engine()),
                p,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(
                        egui::RichText::new(
                            "Includes YouTube, Facebook & Instagram video buttons plus automatic download capture.",
                        )
                        .font(FontId::proportional(11.5))
                        .color(p.text_muted),
                    );
                    if themed_button(
                        ui,
                        &format!("Install Extension for {}", detected.label()),
                        true,
                        p,
                    )
                    .clicked()
                    {
                        match install_extension_for_browser(detected) {
                            Ok(msg) => state.status_message = Some((msg, false)),
                            Err(err) => state.status_message = Some((err, true)),
                        }
                    }
                },
            );

            let ext_root = locate_extensions_dir();
            let chromium_dir = ext_root.join("chromium");
            let firefox_dir = ext_root.join("firefox");

            section_frame(ui, "Chromium (Brave & Chrome)", Some(false), p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if ui
                    .checkbox(
                        &mut store.settings.browser_extensions.chrome_enabled,
                        egui::RichText::new("Enable Brave / Google Chrome capture")
                            .font(FontId::proportional(11.5))
                            .color(p.text_primary),
                    )
                    .changed()
                {
                    dirty = true;
                }

                ui.horizontal_wrapped(|ui| {
                    if themed_button(ui, "Install in Brave", true, p).clicked() {
                        match install_extension_for_browser(BrowserKind::Brave) {
                            Ok(msg) => state.status_message = Some((msg, false)),
                            Err(err) => state.status_message = Some((err, true)),
                        }
                    }
                    if themed_button(ui, "Install in Chrome", false, p).clicked() {
                        match install_extension_for_browser(BrowserKind::Chrome) {
                            Ok(msg) => state.status_message = Some((msg, false)),
                            Err(err) => state.status_message = Some((err, true)),
                        }
                    }
                    if themed_button(ui, "Open Folder", false, p).clicked() {
                        open_download_folder(&chromium_dir.to_string_lossy(), None);
                    }
                });
                ui.label(
                    egui::RichText::new(
                        "Guide: Open brave://extensions/ or chrome://extensions/ -> Enable Developer Mode -> Click 'Load unpacked' (or drag & drop the opened folder).",
                    )
                    .font(FontId::proportional(11.0))
                    .color(p.text_muted),
                );
            });

            section_frame(ui, "Firefox Engine (Zen Browser & Firefox)", Some(true), p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if ui
                    .checkbox(
                        &mut store.settings.browser_extensions.firefox_enabled,
                        egui::RichText::new("Enable Zen Browser / Mozilla Firefox capture")
                            .font(FontId::proportional(11.5))
                            .color(p.text_primary),
                    )
                    .changed()
                {
                    dirty = true;
                }

                ui.horizontal_wrapped(|ui| {
                    if themed_button(ui, "Install in Zen Browser", true, p).clicked() {
                        match install_extension_for_browser(BrowserKind::Zen) {
                            Ok(msg) => state.status_message = Some((msg, false)),
                            Err(err) => state.status_message = Some((err, true)),
                        }
                    }
                    if themed_button(ui, "Install in Firefox", false, p).clicked() {
                        match install_extension_for_browser(BrowserKind::Firefox) {
                            Ok(msg) => state.status_message = Some((msg, false)),
                            Err(err) => state.status_message = Some((err, true)),
                        }
                    }
                    if themed_button(ui, "Open Folder", false, p).clicked() {
                        open_download_folder(&firefox_dir.to_string_lossy(), None);
                    }
                });
                ui.label(
                    egui::RichText::new(
                        "Guide: Open about:debugging#/runtime/this-firefox -> Click 'Load Temporary Add-on...' -> Select manifest.json inside the opened folder.",
                    )
                    .font(FontId::proportional(11.0))
                    .color(p.text_muted),
                );
            });

            section_frame(ui, "Local Device Bridge", None, p, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut port_val = store.settings.browser_extensions.local_bridge_port as u32;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Bridge Port:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(egui::DragValue::new(&mut port_val).range(1024..=65535))
                        .changed()
                    {
                        store.settings.browser_extensions.local_bridge_port = port_val as u16;
                        dirty = true;
                    }
                    ui.label(
                        egui::RichText::new(format!("http://127.0.0.1:{port_val}/capture"))
                            .font(FontId::monospace(11.0))
                            .color(p.text_muted),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Chrome ID:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(
                            TextEdit::singleline(
                                &mut store.settings.browser_extensions.chrome_extension_id,
                            )
                            .hint_text("Optional")
                            .desired_width(140.0)
                            .font(FontId::proportional(11.5)),
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                    ui.label(
                        egui::RichText::new("Firefox ID:")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                    if ui
                        .add(
                            TextEdit::singleline(
                                &mut store.settings.browser_extensions.firefox_addon_id,
                            )
                            .desired_width(170.0)
                            .font(FontId::proportional(11.5)),
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                });
            });
        });

    if dirty {
        store.mark_dirty();
    }

    let _ = Pos2::ZERO;
    action
}
