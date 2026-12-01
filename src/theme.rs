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
    System,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "White",
            Self::System => "System",
        }
    }

    pub fn resolve(self) -> Self {
        match self {
            Self::System => {
                if is_windows_light_theme() {
                    Self::Light
                } else {
                    Self::Dark
                }
            }
            other => other,
        }
    }
}

fn is_windows_light_theme() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegGetValueW(
                hkey: isize,
                lp_sub_key: *const u16,
                lp_value: *const u16,
                dw_flags: u32,
                pdw_type: *mut u32,
                pv_data: *mut u32,
                pcb_data: *mut u32,
            ) -> i32;
        }
        const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
        const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
        let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
        let val: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
        let mut data: u32 = 0;
        let mut size: u32 = 4;
        let res = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data,
                &mut size,
            )
        };
        if res == 0 {
            return data != 0;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentPreset {
    #[default]
    Blue,
    Teal,
    Emerald,
    Amber,
    Violet,
    Custom,
}

impl AccentPreset {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Teal,
        Self::Emerald,
        Self::Amber,
        Self::Violet,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Teal => "Teal",
            Self::Emerald => "Emerald",
            Self::Amber => "Amber",
            Self::Violet => "Violet",
            Self::Custom => "More Colors",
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
        Self::for_mode_accent_custom(mode, accent, [168, 199, 250])
    }

    pub fn for_mode_accent_custom(
        mode: ThemeMode,
        accent: AccentPreset,
        custom_rgb: [u8; 3],
    ) -> Self {
        let resolved = mode.resolve();
        let (acc_dark, acc_light) = match accent {
            AccentPreset::Blue => (
                Color32::from_rgb(168, 199, 250),
                Color32::from_rgb(11, 87, 208),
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
                Color32::from_rgb(208, 188, 255),
                Color32::from_rgb(103, 80, 164),
            ),
            AccentPreset::Custom => {
                let c = Color32::from_rgb(custom_rgb[0], custom_rgb[1], custom_rgb[2]);
                (c, c)
            }
        };
        let acc = match resolved {
            ThemeMode::Dark | ThemeMode::System => acc_dark,
            ThemeMode::Light => acc_light,
        };
        let active_dark = lerp_color(Color32::from_rgb(28, 34, 48), acc, 0.28);
        let active_light = lerp_color(Color32::from_rgb(226, 232, 244), acc, 0.22);

        match resolved {
            ThemeMode::Dark | ThemeMode::System => Self {
                mode: resolved,
                bg_window: Color32::from_rgb(13, 14, 18),
                bg_surface: Color32::from_rgb(24, 26, 32),
                bg_elevated: Color32::from_rgb(32, 35, 43),
                bg_toolbar: Color32::from_rgb(30, 33, 41),
                bg_hover: Color32::from_rgb(44, 49, 60),
                bg_active: active_dark,
                border_subtle: Color32::TRANSPARENT,
                border_highlight: Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 96),
                accent_primary: acc,
                accent_soft: Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 34),
                text_primary: Color32::from_rgb(227, 227, 227),
                text_muted: Color32::from_rgb(154, 160, 166),
                status_ok: Color32::from_rgb(129, 201, 149),
                status_warn: Color32::from_rgb(253, 214, 99),
                status_err: Color32::from_rgb(242, 139, 130),
                glass_backdrop: Color32::from_rgba_unmultiplied(8, 9, 12, 165),
                progress_track: Color32::from_rgb(42, 46, 56),
            },
            ThemeMode::Light => Self {
                mode: resolved,
                bg_window: Color32::from_rgb(240, 244, 249),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(255, 255, 255),
                bg_toolbar: Color32::from_rgb(233, 238, 246),
                bg_hover: Color32::from_rgb(220, 228, 240),
                bg_active: active_light,
                border_subtle: Color32::TRANSPARENT,
                border_highlight: Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 96),
                accent_primary: acc,
                accent_soft: Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 30),
                text_primary: Color32::from_rgb(31, 31, 31),
                text_muted: Color32::from_rgb(95, 99, 104),
                status_ok: Color32::from_rgb(19, 115, 51),
                status_warn: Color32::from_rgb(176, 96, 0),
                status_err: Color32::from_rgb(197, 34, 31),
                glass_backdrop: Color32::from_rgba_unmultiplied(20, 26, 38, 85),
                progress_track: Color32::from_rgb(225, 230, 240),
            },
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let resolved = mode.resolve();
    let p = ThemePalette::for_mode(resolved);
    let mut visuals = match resolved {
        ThemeMode::Dark | ThemeMode::System => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.window_fill = p.bg_elevated;
    visuals.panel_fill = p.bg_window;
    visuals.extreme_bg_color = p.bg_surface;
    visuals.faint_bg_color = p.bg_toolbar;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.bg_fill = p.bg_toolbar;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.bg_fill = p.bg_active;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.bg_stroke = Stroke::NONE;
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
                    ThemeMode::Dark | ThemeMode::System => {
                        Color32::from_rgba_unmultiplied(235, 245, 255, 48)
                    }
                    ThemeMode::Light => Color32::from_rgba_unmultiplied(255, 255, 255, 88),
                };
                ui.painter().rect_filled(shimmer_rect, pill, shimmer_color);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}
