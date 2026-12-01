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
        let mut base = match mode {
            ThemeMode::Dark => Self {
                mode,
                bg_window: Color32::from_rgb(19, 21, 26),
                bg_surface: Color32::from_rgb(26, 29, 36),
                bg_elevated: Color32::from_rgb(33, 37, 46),
                bg_toolbar: Color32::from_rgb(28, 32, 40),
                bg_hover: Color32::from_rgb(44, 53, 68),
                bg_active: Color32::from_rgb(56, 72, 96),
                border_subtle: Color32::from_rgb(46, 52, 64),
                border_highlight: Color32::from_rgb(112, 152, 206),
                accent_primary: Color32::from_rgb(122, 174, 240),
                accent_soft: Color32::from_rgba_unmultiplied(122, 174, 240, 34),
                text_primary: Color32::from_rgb(234, 238, 245),
                text_muted: Color32::from_rgb(144, 154, 170),
                status_ok: Color32::from_rgb(92, 214, 146),
                status_warn: Color32::from_rgb(245, 198, 78),
                status_err: Color32::from_rgb(242, 108, 114),
                glass_backdrop: Color32::from_rgba_unmultiplied(10, 12, 16, 155),
                progress_track: Color32::from_rgb(38, 43, 54),
            },
            ThemeMode::Light => Self {
                mode,
                bg_window: Color32::from_rgb(245, 247, 251),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(255, 255, 255),
                bg_toolbar: Color32::from_rgb(236, 241, 249),
                bg_hover: Color32::from_rgb(220, 233, 250),
                bg_active: Color32::from_rgb(198, 219, 246),
                border_subtle: Color32::from_rgb(214, 223, 236),
                border_highlight: Color32::from_rgb(78, 138, 218),
                accent_primary: Color32::from_rgb(38, 108, 212),
                accent_soft: Color32::from_rgba_unmultiplied(38, 108, 212, 24),
                text_primary: Color32::from_rgb(24, 30, 42),
                text_muted: Color32::from_rgb(100, 112, 134),
                status_ok: Color32::from_rgb(22, 163, 74),
                status_warn: Color32::from_rgb(202, 138, 4),
                status_err: Color32::from_rgb(220, 38, 38),
                glass_backdrop: Color32::from_rgba_unmultiplied(24, 32, 48, 85),
                progress_track: Color32::from_rgb(218, 228, 244),
            },
        };
        let (acc_dark, acc_light) = match accent {
            AccentPreset::Blue => (
                Color32::from_rgb(122, 174, 240),
                Color32::from_rgb(38, 108, 212),
            ),
            AccentPreset::Teal => (
                Color32::from_rgb(76, 198, 214),
                Color32::from_rgb(14, 134, 158),
            ),
            AccentPreset::Emerald => (
                Color32::from_rgb(86, 206, 144),
                Color32::from_rgb(22, 152, 86),
            ),
            AccentPreset::Amber => (
                Color32::from_rgb(242, 188, 72),
                Color32::from_rgb(196, 128, 12),
            ),
            AccentPreset::Violet => (
                Color32::from_rgb(174, 134, 248),
                Color32::from_rgb(112, 62, 206),
            ),
        };
        let acc = match mode {
            ThemeMode::Dark => acc_dark,
            ThemeMode::Light => acc_light,
        };
        base.accent_primary = acc;
        base.accent_soft = Color32::from_rgba_unmultiplied(
            acc.r(),
            acc.g(),
            acc.b(),
            if mode == ThemeMode::Dark { 34 } else { 26 },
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
