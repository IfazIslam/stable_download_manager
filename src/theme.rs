use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke};
use serde::{Deserialize, Serialize};

pub const TITLE_BAR_HEIGHT: f32 = 38.0;
pub const SIDEBAR_WIDTH: f32 = 186.0;
pub const WINDOW_CORNER_RADIUS: u8 = 14;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark (Gray & Mild Blue)",
            Self::Light => "Light (Off-White & Soft Blue)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentPreset {
    #[default]
    Blue,
    Teal,
    Emerald,
    Amber,
    Violet,
}

impl AccentPreset {
    pub const ALL: [Self; 5] = [
        Self::Blue,
        Self::Teal,
        Self::Emerald,
        Self::Amber,
        Self::Violet,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Teal => "Teal",
            Self::Emerald => "Emerald",
            Self::Amber => "Amber",
            Self::Violet => "Violet",
        }
    }
}

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub mode: ThemeMode,
    pub bg_window: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_toolbar: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub border_subtle: Color32,
    pub border_highlight: Color32,
    pub accent_primary: Color32,
    pub accent_soft: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub status_ok: Color32,
    pub status_warn: Color32,
    pub status_err: Color32,
    pub glass_backdrop: Color32,
    pub progress_track: Color32,
}

impl ThemePalette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        Self::for_mode_and_accent(mode, AccentPreset::Blue)
    }

    pub fn for_mode_and_accent(mode: ThemeMode, accent: AccentPreset) -> Self {
        let (acc_dark, acc_light) = match accent {
            AccentPreset::Blue => (
                Color32::from_rgb(168, 199, 250), // Google Material 3 Blue Primary (Dark)
                Color32::from_rgb(11, 87, 208),   // Google Blue 600 (Light)
            ),
            AccentPreset::Teal => (
                Color32::from_rgb(128, 218, 228),
                Color32::from_rgb(0, 104, 116),
            ),
            AccentPreset::Emerald => (
                Color32::from_rgb(129, 224, 168),
                Color32::from_rgb(20, 108, 46),
            ),
            AccentPreset::Amber => (
                Color32::from_rgb(248, 200, 100),
                Color32::from_rgb(176, 96, 0),
            ),
            AccentPreset::Violet => (
                Color32::from_rgb(208, 188, 255), // Material 3 Baseline Violet
                Color32::from_rgb(103, 80, 164),
            ),
        };
        let acc = match mode {
            ThemeMode::Dark => acc_dark,
            ThemeMode::Light => acc_light,
        };

        let mut base = match mode {
            ThemeMode::Dark => Self {
                mode,
                bg_window: lerp_color(Color32::from_rgb(17, 19, 24), acc, 0.03),
                bg_surface: lerp_color(Color32::from_rgb(24, 27, 35), acc, 0.045),
                bg_elevated: lerp_color(Color32::from_rgb(31, 35, 46), acc, 0.06),
                bg_toolbar: lerp_color(Color32::from_rgb(27, 31, 40), acc, 0.05),
                bg_hover: lerp_color(Color32::from_rgb(41, 47, 62), acc, 0.10),
                bg_active: lerp_color(Color32::from_rgb(52, 62, 84), acc, 0.18),
                border_subtle: lerp_color(Color32::from_rgb(48, 54, 68), acc, 0.08),
                border_highlight: lerp_color(Color32::from_rgb(90, 108, 140), acc, 0.45),
                accent_primary: acc,
                accent_soft: Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 36),
                text_primary: Color32::from_rgb(227, 230, 238),
                text_muted: Color32::from_rgb(154, 162, 178),
                status_ok: Color32::from_rgb(129, 224, 168),
                status_warn: Color32::from_rgb(248, 200, 100),
                status_err: Color32::from_rgb(242, 139, 130),
                glass_backdrop: Color32::from_rgba_unmultiplied(11, 13, 18, 165),
                progress_track: lerp_color(Color32::from_rgb(38, 43, 56), acc, 0.08),
            },
            ThemeMode::Light => Self {
                mode,
                bg_window: lerp_color(Color32::from_rgb(244, 247, 252), acc, 0.025),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(255, 255, 255),
                bg_toolbar: lerp_color(Color32::from_rgb(235, 240, 249), acc, 0.04),
                bg_hover: lerp_color(Color32::from_rgb(222, 231, 246), acc, 0.09),
                bg_active: lerp_color(Color32::from_rgb(202, 218, 244), acc, 0.16),
                border_subtle: lerp_color(Color32::from_rgb(214, 221, 234), acc, 0.07),
                border_highlight: lerp_color(Color32::from_rgb(110, 140, 195), acc, 0.45),
                accent_primary: acc,
                accent_soft: Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 26),
                text_primary: Color32::from_rgb(31, 31, 31),
                text_muted: Color32::from_rgb(95, 99, 104),
                status_ok: Color32::from_rgb(20, 108, 46),
                status_warn: Color32::from_rgb(176, 96, 0),
                status_err: Color32::from_rgb(179, 38, 30),
                glass_backdrop: Color32::from_rgba_unmultiplied(24, 32, 48, 85),
                progress_track: lerp_color(Color32::from_rgb(222, 229, 242), acc, 0.08),
            },
        };
        base.accent_primary = acc;
        base.accent_soft = Color32::from_rgba_unmultiplied(
            acc.r(),
            acc.g(),
            acc.b(),
            if mode == ThemeMode::Dark { 36 } else { 26 },
        );
        base
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = ThemePalette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.window_fill = p.bg_elevated;
    visuals.panel_fill = p.bg_window;
    visuals.extreme_bg_color = p.bg_surface;
    visuals.faint_bg_color = p.bg_toolbar;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.inactive.bg_fill = p.bg_toolbar;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_highlight);
    visuals.widgets.active.bg_fill = p.bg_active;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent_primary);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent_primary);
    visuals.slider_trailing_fill = true;
    visuals.widgets.inactive.expansion = 0.0;
    visuals.widgets.hovered.expansion = 1.0;
    ctx.set_visuals(visuals);
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn anim_hover(ctx: &egui::Context, id: egui::Id, hovered: bool) -> f32 {
    let t = ctx.animate_bool_with_time(id.with("hov"), hovered, 0.22);
    t * t * (3.0 - 2.0 * t)
}

pub fn anim_press(ctx: &egui::Context, id: egui::Id, pressed: bool) -> f32 {
    ctx.animate_bool_with_time(id.with("prs"), pressed, 0.11)
}

pub fn anim_expand(ctx: &egui::Context, id: egui::Id, open: bool) -> f32 {
    ease_out_cubic(ctx.animate_bool_with_time(id.with("exp"), open, 0.24))
}

pub fn draw_animated_progress_bar(
    ui: &mut egui::Ui,
    rect: Rect,
    fraction: f32,
    is_downloading: bool,
    fill_color: Color32,
    palette: &ThemePalette,
) {
    let pill = CornerRadius::same(255);
    ui.painter().rect_filled(rect, pill, palette.progress_track);

    let bar_color = fill_color;
    let clamped = fraction.clamp(0.0, 1.0);
    if clamped > 0.002 {
        let fill_w = (rect.width() * clamped).max(rect.height().min(rect.width()));
        let fill_rect = Rect::from_min_size(rect.min, egui::Vec2::new(fill_w, rect.height()));
        ui.painter().rect_filled(fill_rect, pill, bar_color);

        if is_downloading && fill_w > rect.height() + 8.0 {
            let t = ui.input(|i| i.time) as f32;
            let cycle = (t * 1.35).fract();
            let sweep_w = (fill_w * 0.32).clamp(16.0, 72.0);
            let pad = rect.height() * 0.45;
            let inner_left = fill_rect.left() + pad;
            let inner_right = fill_rect.right() - pad;
            let start_x = inner_left - sweep_w + ((inner_right - inner_left) + sweep_w) * cycle;
            let end_x = start_x + sweep_w;
            let clipped_min = start_x.max(inner_left);
            let clipped_max = end_x.min(inner_right);
            if clipped_max > clipped_min {
                let shimmer_rect = Rect::from_min_max(
                    Pos2::new(clipped_min, fill_rect.top()),
                    Pos2::new(clipped_max, fill_rect.bottom()),
                );
                let shimmer_color = match palette.mode {
                    ThemeMode::Dark => Color32::from_rgba_unmultiplied(235, 245, 255, 48),
                    ThemeMode::Light => Color32::from_rgba_unmultiplied(255, 255, 255, 88),
                };
                ui.painter().rect_filled(shimmer_rect, pill, shimmer_color);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}
