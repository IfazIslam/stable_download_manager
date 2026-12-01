use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};
use serde::{Deserialize, Serialize};

use crate::config::SyncState;
use crate::theme::ThemePalette;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    NewDownload,
    Resume,
    Pause,
    StartQueue,
    StopQueue,
    Queue,
    StopAll,
    Delete,
    Settings,
}

impl ToolbarAction {
    pub const ALL: [Self; 9] = [
        Self::NewDownload,
        Self::Resume,
        Self::Pause,
        Self::StartQueue,
        Self::StopQueue,
        Self::Queue,
        Self::StopAll,
        Self::Delete,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NewDownload => "New Download",
            Self::Resume => "Resume",
            Self::Pause => "Pause",
            Self::StartQueue => "Start Queue",
            Self::StopQueue => "Stop Queue",
            Self::Queue => "Queue",
            Self::StopAll => "Stop All",
            Self::Delete => "Delete",
            Self::Settings => "Settings",
        }
    }

    pub fn is_accent(self) -> bool {
        matches!(self, Self::NewDownload)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    All,
    Main,
    Compressed,
    Programs,
    Videos,
    Musics,
    Pictures,
    Document,
    History,
    Unfinished,
    Finished,
    Queues,
}

impl Category {
    pub const PRIMARY: [Self; 7] = [
        Self::All,
        Self::Compressed,
        Self::Programs,
        Self::Videos,
        Self::Musics,
        Self::Pictures,
        Self::Document,
    ];

    pub const STATUS: [Self; 4] = [Self::History, Self::Unfinished, Self::Finished, Self::Queues];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Main => "All",
            Self::Compressed => "Compressed",
            Self::Programs => "Programs",
            Self::Videos => "Videos",
            Self::Musics => "Musics",
            Self::Pictures => "Pictures",
            Self::Document => "Document",
            Self::History => "History",
            Self::Unfinished => "Unfinished",
            Self::Finished => "Finished",
            Self::Queues => "Queues",
        }
    }
}

pub fn draw_logo(painter: &egui::Painter, rect: Rect, palette: &ThemePalette) {
    painter.rect_filled(rect, CornerRadius::same(6), palette.accent_primary);

    let c = rect.center();
    let fg = Color32::WHITE;
    let stroke = Stroke::new(1.8_f32, fg);
    // Crisp downward arrow
    let top = Pos2::new(c.x, c.y - 4.8);
    let tip = Pos2::new(c.x, c.y + 1.8);
    painter.line_segment([top, tip], stroke);
    painter.line_segment([Pos2::new(c.x - 3.3, c.y - 1.2), tip], stroke);
    painter.line_segment([Pos2::new(c.x + 3.3, c.y - 1.2), tip], stroke);
    // Tray base
    painter.line_segment(
        [Pos2::new(c.x - 4.6, c.y + 3.2), Pos2::new(c.x - 4.6, c.y + 5.0)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - 4.6, c.y + 5.0), Pos2::new(c.x + 4.6, c.y + 5.0)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + 4.6, c.y + 5.0), Pos2::new(c.x + 4.6, c.y + 3.2)],
        stroke,
    );
}

pub fn draw_search_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    let ring_center = Pos2::new(c.x - 1.5, c.y - 1.5);
    painter.circle_stroke(ring_center, 4.2, s);
    painter.line_segment(
        [Pos2::new(c.x + 1.6, c.y + 1.6), Pos2::new(c.x + 5.2, c.y + 5.2)],
        s,
    );
}

pub fn draw_browser_icon(painter: &egui::Painter, c: Pos2, is_firefox: bool, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    painter.circle_stroke(c, 6.0, s);
    if is_firefox {
        painter.circle_stroke(Pos2::new(c.x + 0.5, c.y + 0.5), 2.8, s);
        painter.line_segment([Pos2::new(c.x - 4.0, c.y - 3.5), Pos2::new(c.x - 1.0, c.y - 1.0)], s);
    } else {
        painter.circle_filled(c, 2.2, color);
        painter.line_segment([Pos2::new(c.x, c.y - 2.2), Pos2::new(c.x + 5.2, c.y - 2.2)], s);
        painter.line_segment([Pos2::new(c.x - 2.0, c.y + 1.2), Pos2::new(c.x - 4.5, c.y + 4.2)], s);
    }
}

pub fn draw_sync_icon(
    ui: &mut egui::Ui,
    c: Pos2,
    state: SyncState,
    palette: &ThemePalette,
) {
    let spinning = matches!(state, SyncState::Pending | SyncState::Saving);
    let color = match state {
        SyncState::Synced => palette.status_ok,
        SyncState::Pending => palette.status_warn,
        SyncState::Saving => palette.accent_primary,
        SyncState::Error => palette.status_err,
    };
    let angle = if spinning {
        ui.ctx().request_repaint();
        (ui.input(|i| i.time) * 4.2) as f32
    } else {
        0.0
    };

    let r = 6.2_f32;
    let s = Stroke::new(1.5_f32, color);
    for arc_idx in 0..2 {
        let base_a = angle + (arc_idx as f32) * std::f32::consts::PI;
        let steps = 8;
        let mut pts = Vec::with_capacity(steps + 1);
        for k in 0..=steps {
            let a = base_a + (k as f32 / steps as f32) * 2.15;
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
        if let Some(&tip) = pts.last() {
            let end_a = base_a + 2.15;
            let tang = Pos2::new(-end_a.sin(), end_a.cos());
            let norm = Pos2::new(end_a.cos(), end_a.sin());
            ui.painter().line_segment(
                [tip, Pos2::new(tip.x - tang.x * 3.0 - norm.x * 1.5, tip.y - tang.y * 3.0 - norm.y * 1.5)],
                s,
            );
            ui.painter().line_segment(
                [tip, Pos2::new(tip.x - tang.x * 1.2 + norm.x * 2.8, tip.y - tang.y * 1.2 + norm.y * 2.8)],
                s,
            );
        }
        ui.painter().add(egui::Shape::line(pts, s));
    }
}

pub fn draw_section_icon(painter: &egui::Painter, c: Pos2, kind: u8, color: Color32) {
    let s = Stroke::new(1.45_f32, color);
    match kind {
        0 => {
            // Material Palette / Appearance
            painter.circle_stroke(c, 5.8, s);
            painter.circle_filled(Pos2::new(c.x - 2.2, c.y - 1.6), 1.25, color);
            painter.circle_filled(Pos2::new(c.x + 2.0, c.y - 1.8), 1.25, color);
            painter.circle_filled(Pos2::new(c.x + 2.3, c.y + 1.5), 1.25, color);
            painter.circle_filled(Pos2::new(c.x - 1.2, c.y + 2.3), 1.35, color);
        }
        1 => {
            // Material Folder / Storage
            painter.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(c.x - 6.0, c.y - 3.5),
                    Pos2::new(c.x + 6.0, c.y + 4.8),
                ),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment(
                [Pos2::new(c.x - 5.5, c.y - 4.8), Pos2::new(c.x - 1.0, c.y - 4.8)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 1.0, c.y - 4.8), Pos2::new(c.x + 0.5, c.y - 3.5)],
                s,
            );
        }
        2 => {
            // Material Download / Speed
            painter.line_segment([Pos2::new(c.x, c.y - 5.2), Pos2::new(c.x, c.y + 2.2)], s);
            painter.line_segment([Pos2::new(c.x - 3.2, c.y - 0.8), Pos2::new(c.x, c.y + 2.4)], s);
            painter.line_segment([Pos2::new(c.x + 3.2, c.y - 0.8), Pos2::new(c.x, c.y + 2.4)], s);
            painter.line_segment([Pos2::new(c.x - 5.0, c.y + 5.0), Pos2::new(c.x + 5.0, c.y + 5.0)], s);
        }
        3 => {
            // Extensions / Globe
            draw_browser_icon(painter, c, false, color);
        }
        4 => {
            // Material Database / Dataset
            let top = Rect::from_center_size(Pos2::new(c.x, c.y - 3.4), Vec2::new(10.5, 4.0));
            painter.rect_stroke(top, CornerRadius::same(2), s, StrokeKind::Inside);
            painter.line_segment([Pos2::new(c.x - 5.0, c.y - 2.0), Pos2::new(c.x - 5.0, c.y + 4.2)], s);
            painter.line_segment([Pos2::new(c.x + 5.0, c.y - 2.0), Pos2::new(c.x + 5.0, c.y + 4.2)], s);
            painter.line_segment([Pos2::new(c.x - 5.0, c.y + 1.2), Pos2::new(c.x + 5.0, c.y + 1.2)], s);
            painter.line_segment([Pos2::new(c.x - 5.0, c.y + 4.2), Pos2::new(c.x + 5.0, c.y + 4.2)], s);
        }
        _ => {
            // Privacy / Shield
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(9.5, 11.0)),
                CornerRadius::same(3),
                s,
                StrokeKind::Inside,
            );
            painter.circle_filled(c, 1.8, color);
        }
    }
}

pub fn draw_toolbar_icon(
    painter: &egui::Painter,
    c: Pos2,
    action: ToolbarAction,
    color: Color32,
) {
    let s = Stroke::new(1.4_f32, color);
    match action {
        ToolbarAction::NewDownload => {
            let top = Pos2::new(c.x, c.y - 5.0);
            let bot = Pos2::new(c.x, c.y + 2.0);
            painter.line_segment([top, bot], s);
            painter.line_segment([Pos2::new(c.x - 3.0, c.y - 1.0), bot], s);
            painter.line_segment([Pos2::new(c.x + 3.0, c.y - 1.0), bot], s);
            painter.line_segment(
                [Pos2::new(c.x - 5.0, c.y + 4.5), Pos2::new(c.x + 5.0, c.y + 4.5)],
                s,
            );
        }
        ToolbarAction::Resume => {
            let pts = vec![
                Pos2::new(c.x - 3.0, c.y - 4.5),
                Pos2::new(c.x + 4.5, c.y),
                Pos2::new(c.x - 3.0, c.y + 4.5),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        ToolbarAction::Pause => {
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x - 2.5, c.y), Vec2::new(2.2, 8.5)),
                CornerRadius::ZERO,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x + 2.5, c.y), Vec2::new(2.2, 8.5)),
                CornerRadius::ZERO,
                color,
            );
        }
        ToolbarAction::StartQueue => {
            let pts = vec![
                Pos2::new(c.x - 5.0, c.y - 3.5),
                Pos2::new(c.x, c.y),
                Pos2::new(c.x - 5.0, c.y + 3.5),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment([Pos2::new(c.x + 2.0, c.y - 3.5), Pos2::new(c.x + 5.5, c.y - 3.5)], s);
            painter.line_segment([Pos2::new(c.x + 2.0, c.y), Pos2::new(c.x + 5.5, c.y)], s);
            painter.line_segment([Pos2::new(c.x + 2.0, c.y + 3.5), Pos2::new(c.x + 5.5, c.y + 3.5)], s);
        }
        ToolbarAction::StopQueue => {
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x - 2.5, c.y), Vec2::splat(5.5)),
                CornerRadius::ZERO,
                color,
            );
            painter.line_segment([Pos2::new(c.x + 2.0, c.y - 3.5), Pos2::new(c.x + 5.5, c.y - 3.5)], s);
            painter.line_segment([Pos2::new(c.x + 2.0, c.y), Pos2::new(c.x + 5.5, c.y)], s);
            painter.line_segment([Pos2::new(c.x + 2.0, c.y + 3.5), Pos2::new(c.x + 5.5, c.y + 3.5)], s);
        }
        ToolbarAction::Queue => {
            for dy in [-3.5_f32, 0.0_f32, 3.5_f32] {
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x - 4.0, c.y + dy), Vec2::splat(1.8)),
                    CornerRadius::ZERO,
                    color,
                );
                painter.line_segment(
                    [Pos2::new(c.x - 1.0, c.y + dy), Pos2::new(c.x + 5.5, c.y + dy)],
                    s,
                );
            }
        }
        ToolbarAction::StopAll => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(9.5)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_center_size(c, Vec2::splat(5.0)),
                CornerRadius::ZERO,
                color,
            );
        }
        ToolbarAction::Delete => {
            painter.line_segment(
                [Pos2::new(c.x - 4.0, c.y - 4.0), Pos2::new(c.x + 4.0, c.y + 4.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 4.0, c.y - 4.0), Pos2::new(c.x - 4.0, c.y + 4.0)],
                s,
            );
        }
        ToolbarAction::Settings => {
            painter.circle_stroke(c, 3.8, s);
            painter.circle_filled(c, 1.4, color);
            for (dx, dy) in [(0.0, -5.5), (0.0, 5.5), (-5.5, 0.0), (5.5, 0.0)] {
                painter.line_segment(
                    [Pos2::new(c.x + dx * 0.72, c.y + dy * 0.72), Pos2::new(c.x + dx, c.y + dy)],
                    s,
                );
            }
        }
    }
}

pub fn draw_category_icon(
    painter: &egui::Painter,
    c: Pos2,
    category: Category,
    color: Color32,
) {
    let s = Stroke::new(1.25_f32, color);
    match category {
        Category::All => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(10.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_center_size(c, Vec2::splat(4.0)),
                CornerRadius::ZERO,
                color,
            );
        }
        Category::Main => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(10.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], s);
            painter.line_segment([Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 5.0)], s);
        }
        Category::Compressed => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(10.0, 9.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x, c.y - 4.5), Pos2::new(c.x, c.y + 4.5)], s);
            painter.line_segment([Pos2::new(c.x - 2.0, c.y - 1.5), Pos2::new(c.x + 2.0, c.y - 1.5)], s);
            painter.line_segment([Pos2::new(c.x - 2.0, c.y + 1.5), Pos2::new(c.x + 2.0, c.y + 1.5)], s);
        }
        Category::Programs => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(11.0, 9.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x - 3.5, c.y - 1.5), Pos2::new(c.x - 1.5, c.y)], s);
            painter.line_segment([Pos2::new(c.x - 1.5, c.y), Pos2::new(c.x - 3.5, c.y + 1.5)], s);
            painter.line_segment([Pos2::new(c.x + 0.5, c.y + 1.5), Pos2::new(c.x + 3.5, c.y + 1.5)], s);
        }
        Category::Videos => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(11.0, 9.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            let pts = vec![
                Pos2::new(c.x - 1.5, c.y - 2.5),
                Pos2::new(c.x + 2.5, c.y),
                Pos2::new(c.x - 1.5, c.y + 2.5),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Category::Musics => {
            for (dx, h) in [(-3.5_f32, 3.0_f32), (-1.0, 5.0), (1.5, 4.0), (4.0, 2.5)] {
                painter.line_segment(
                    [Pos2::new(c.x + dx, c.y - h), Pos2::new(c.x + dx, c.y + h)],
                    s,
                );
            }
        }
        Category::Pictures => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(11.0, 9.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.0, c.y + 3.0), Pos2::new(c.x - 1.0, c.y - 0.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 1.0, c.y - 0.5), Pos2::new(c.x + 1.5, c.y + 2.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.0, c.y + 1.5), Pos2::new(c.x + 4.0, c.y + 3.0)],
                s,
            );
        }
        Category::Document => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(9.0, 11.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
            painter.line_segment([Pos2::new(c.x - 2.5, c.y - 2.0), Pos2::new(c.x + 2.5, c.y - 2.0)], s);
            painter.line_segment([Pos2::new(c.x - 2.5, c.y + 0.5), Pos2::new(c.x + 2.5, c.y + 0.5)], s);
            painter.line_segment([Pos2::new(c.x - 2.5, c.y + 3.0), Pos2::new(c.x + 1.0, c.y + 3.0)], s);
        }
        Category::History => {
            painter.circle_stroke(c, 4.8, s);
            painter.line_segment([c, Pos2::new(c.x, c.y - 2.8)], s);
            painter.line_segment([c, Pos2::new(c.x + 2.4, c.y)], s);
            painter.line_segment([Pos2::new(c.x - 4.8, c.y - 1.5), Pos2::new(c.x - 3.0, c.y - 3.2)], s);
        }
        Category::Unfinished => {
            painter.circle_stroke(c, 4.8, s);
            painter.line_segment([c, Pos2::new(c.x, c.y - 3.0)], s);
            painter.line_segment([c, Pos2::new(c.x + 2.5, c.y + 1.0)], s);
        }
        Category::Finished => {
            painter.circle_stroke(c, 4.8, s);
            painter.line_segment(
                [Pos2::new(c.x - 2.2, c.y + 0.2), Pos2::new(c.x - 0.5, c.y + 2.2)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 0.5, c.y + 2.2), Pos2::new(c.x + 2.8, c.y - 2.0)],
                s,
            );
        }
        Category::Queues => {
            for dy in [-3.0_f32, 0.0_f32, 3.0_f32] {
                painter.line_segment(
                    [Pos2::new(c.x - 4.5, c.y + dy), Pos2::new(c.x + 4.5, c.y + dy)],
                    s,
                );
            }
        }
    }
}
