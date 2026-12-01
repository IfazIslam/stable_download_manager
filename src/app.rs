use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Sense,
    Stroke, StrokeKind, TextEdit, Vec2,
};

use crate::bridge::{
    apply_github_update_async, check_github_update_async, start_local_bridge, CapturedDownload,
    UpdateApplyEvent, UpdateInfo,
};
use crate::browser_view::{render_browser_extensions_page, BrowserViewAction, BrowserViewState};
use crate::config::{LocalStore, SyncState};
use crate::downloader::{
    analyze_url_async, delete_downloaded_file, detect_category, format_bytes, format_duration,
    format_speed, open_download_folder, send_windows_notification, AnalyzeResult, DownloadItem,
    DownloadManager, DownloadStatus, FormatOption,
};
use crate::icons::{
    draw_category_icon, draw_logo, draw_search_icon, draw_sync_icon, draw_toolbar_icon, Category,
    ToolbarAction,
};
use crate::settings_view::{render_settings_page, SettingsAction, SettingsState};
use crate::theme::{
    anim_expand, anim_hover, anim_press, draw_animated_progress_bar, lerp_color, ThemePalette,
    SIDEBAR_WIDTH, TITLE_BAR_HEIGHT, WINDOW_CORNER_RADIUS,
};
use crate::tray::{TrayEvent, TrayHandle, TrayTheme};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TopMenu {
    File,
    Task,
    Tools,
    Help,
}

impl TopMenu {
    const ALL: [Self; 4] = [Self::File, Self::Task, Self::Tools, Self::Help];

    fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Task => "Task",
            Self::Tools => "Tools",
            Self::Help => "Help",
        }
    }

    fn items(self) -> &'static [&'static str] {
        match self {
            Self::File => &["New Download", "Exit"],
            Self::Task => &["Start Queue", "Stop Queue", "Stop All", "Delete"],
            Self::Tools => &["Browser Extensions", "Settings"],
            Self::Help => &["Documentation", "Keyboard Shortcuts", "Check for Updates", "About"],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Downloads,
    Settings,
    BrowserExtensions,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HelpModal {
    Documentation,
    Shortcuts,
    Updates,
    About,
}

pub struct DownloadManagerApp {
    store: LocalStore,
    download_manager: Arc<Mutex<DownloadManager>>,
    settings_state: SettingsState,
    browser_state: BrowserViewState,
    bridge_rx: Receiver<CapturedDownload>,
    open_menu: Option<TopMenu>,
    menu_anchor_rects: [Rect; 4],
    search_anchor_rect: Rect,
    active_view: ActiveView,
    search_open: bool,
    search_query: String,
    queue_running: bool,
    new_download_open: bool,
    format_dropdown_open: bool,
    new_download_url: String,
    new_download_filename: String,
    new_download_dir: String,
    new_download_folder_rx: Option<Receiver<PathBuf>>,
    analyze_rx: Option<Receiver<Result<AnalyzeResult, String>>>,
    analyzed_title: Option<String>,
    analyzed_formats: Vec<FormatOption>,
    selected_format_idx: usize,
    analyze_error: Option<String>,
    last_analyzed_url: String,
    selected_download_id: Option<u64>,
    open_download_windows: Vec<u64>,
    popup_topmost_until: HashMap<u64, Instant>,
    rounded_popups: HashSet<u64>,
    popup_shared: Arc<Mutex<PopupSharedState>>,
    main_topmost_until: Option<Instant>,
    properties_modal_id: Option<u64>,
    delete_confirm_id: Option<u64>,
    help_modal: Option<HelpModal>,
    update_check_rx: Option<Receiver<Result<UpdateInfo, String>>>,
    update_apply_rx: Option<Receiver<UpdateApplyEvent>>,
    update_apply_progress: Option<(String, f32)>,
    update_info: Option<UpdateInfo>,
    update_status: Option<(String, bool)>,
    logo_texture: Option<egui::TextureHandle>,
    notification_banner: Option<(String, String, Option<String>, Instant)>,
    tray: TrayHandle,
    really_exit: Arc<AtomicBool>,
}

impl DownloadManagerApp {
    pub fn new(store: LocalStore, ctx: egui::Context) -> Self {
        let default_dir = store.settings.download_dir.clone();
        let bridge_port = store.settings.browser_extensions.local_bridge_port;
        let really_exit = Arc::new(AtomicBool::new(false));
        let tray = TrayHandle::start(ctx.clone(), Arc::clone(&really_exit));
        let bridge_rx = start_local_bridge(bridge_port, Some(ctx));
        let download_manager = Arc::new(Mutex::new(DownloadManager::default()));
        let (bg_tx, bg_rx) = mpsc::channel::<PopupCmd>();
        let popup_shared = Arc::new(Mutex::new(PopupSharedState {
            bg_tx: Some(bg_tx),
            segments: store.settings.segments_per_download,
            ..Default::default()
        }));
        spawn_download_bg_thread(
            Arc::clone(&download_manager),
            Arc::clone(&popup_shared),
            bg_rx,
        );
        Self {
            store,
            download_manager,
            settings_state: SettingsState::default(),
            browser_state: BrowserViewState::default(),
            bridge_rx,
            open_menu: None,
            menu_anchor_rects: [Rect::NOTHING; 4],
            search_anchor_rect: Rect::NOTHING,
            active_view: ActiveView::Downloads,
            search_open: false,
            search_query: String::new(),
            queue_running: false,
            new_download_open: false,
            format_dropdown_open: false,
            new_download_url: String::new(),
            new_download_filename: String::new(),
            new_download_dir: default_dir,
            new_download_folder_rx: None,
            analyze_rx: None,
            analyzed_title: None,
            analyzed_formats: Vec::new(),
            selected_format_idx: 0,
            analyze_error: None,
            last_analyzed_url: String::new(),
            selected_download_id: None,
            open_download_windows: Vec::new(),
            popup_topmost_until: HashMap::new(),
            rounded_popups: HashSet::new(),
            popup_shared,
            main_topmost_until: None,
            properties_modal_id: None,
            delete_confirm_id: None,
            help_modal: None,
            update_check_rx: None,
            update_apply_rx: None,
            update_apply_progress: None,
            update_info: None,
            update_status: None,
            logo_texture: None,
            notification_banner: None,
            tray,
            really_exit,
        }
    }

    fn dm_has_active(&self) -> bool {
        self.download_manager.lock().unwrap().has_active()
    }

    fn dm_active_count(&self) -> usize {
        self.download_manager.lock().unwrap().active_count()
    }

    fn dm_start(&self, item: &mut DownloadItem, segments: u32) {
        self.download_manager.lock().unwrap().start(item, segments);
    }

    fn dm_stop(&self, item: &mut DownloadItem) {
        self.download_manager.lock().unwrap().stop(item);
    }

    fn dm_stop_all(&self, items: &mut [DownloadItem]) {
        self.download_manager.lock().unwrap().stop_all(items);
    }

    fn minimize_to_tray(&mut self, ctx: &egui::Context) {
        self.open_menu = None;
        self.search_open = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn restore_from_tray(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn paint_app_logo(&self, painter: &egui::Painter, rect: Rect, p: &ThemePalette) {
        if let Some(tex) = &self.logo_texture {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            draw_logo(painter, rect, p);
        }
    }

    fn palette(&self) -> ThemePalette {
        ThemePalette::for_mode_accent_custom(
            self.store.settings.theme_mode,
            self.store.settings.accent_preset,
            self.store.settings.custom_accent_rgb,
        )
    }

    fn open_new_download_modal(&mut self) {
        self.new_download_dir = self.store.settings.download_dir.clone();
        self.new_download_filename.clear();
        self.analyzed_title = None;
        self.analyzed_formats.clear();
        self.selected_format_idx = 0;
        self.analyze_error = None;
        self.analyze_rx = None;
        self.last_analyzed_url.clear();
        self.format_dropdown_open = false;
        self.new_download_open = true;
    }

    fn open_captured_download(&mut self, cap: CapturedDownload, ctx: &egui::Context) {
        let src = cap.source.as_deref().unwrap_or("browser");
        let clean_url = cap.url.trim().to_owned();
        let cleaned_title = cap
            .title
            .as_deref()
            .map(|t| t.trim_end_matches(" - YouTube").trim().to_owned())
            .filter(|t| !t.is_empty());

        self.new_download_dir = self.store.settings.download_dir.clone();
        self.new_download_url = clean_url.clone();
        self.new_download_filename = cap
            .filename
            .clone()
            .or_else(|| cleaned_title.clone())
            .unwrap_or_default();
        self.analyzed_title = cleaned_title.clone();
        self.analyzed_formats.clear();
        self.selected_format_idx = 0;
        self.analyze_error = None;
        self.analyze_rx = None;
        self.last_analyzed_url = clean_url.clone();
        self.format_dropdown_open = false;
        self.new_download_open = true;
        self.active_view = ActiveView::Downloads;

        if let Some(ref spec) = cap.format_spec {
            // Pre-populate formats immediately so user can pick folder & hit Start Download with zero wait
            let preset_label = match spec.as_str() {
                "bv*+ba/b/bv*" => "Max Available (Best Video + Audio)",
                "ba/b" => "Audio Only (Best Audio)",
                s if s.contains("2160") => "2160p 4K",
                s if s.contains("1440") => "1440p 2K",
                s if s.contains("1080") => "1080p HD",
                s if s.contains("720") => "720p HD",
                s if s.contains("480") => "480p",
                s if s.contains("360") => "360p",
                _ => "Selected Quality",
            };
            self.analyzed_formats.push(FormatOption {
                label: preset_label.to_owned(),
                format_spec: spec.clone(),
            });
            if spec != "bv*+ba/b/bv*" {
                self.analyzed_formats.push(FormatOption {
                    label: "Max Available (Best Video + Audio)".to_owned(),
                    format_spec: "bv*+ba/b/bv*".to_owned(),
                });
            }
            if spec != "ba/b" {
                self.analyzed_formats.push(FormatOption {
                    label: "Audio Only (Best Audio)".to_owned(),
                    format_spec: "ba/b".to_owned(),
                });
            }
        } else {
            self.trigger_analyze();
        }

        self.main_topmost_until = Some(Instant::now() + Duration::from_millis(450));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.store
            .record_action(format!("[CAPTURE:{src}] {}", self.new_download_url));
    }

    fn trigger_analyze(&mut self) {
        let url = self.new_download_url.trim().to_owned();
        if url.is_empty() {
            return;
        }
        self.last_analyzed_url = url.clone();
        self.analyzed_title = None;
        self.analyzed_formats.clear();
        self.selected_format_idx = 0;
        self.analyze_error = None;
        self.format_dropdown_open = false;
        self.analyze_rx = Some(analyze_url_async(url));
    }

    fn poll_analyze(&mut self) {
        let Some(rx) = &self.analyze_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(res)) => {
                if self.new_download_filename.trim().is_empty() && !res.title.is_empty() {
                    self.new_download_filename = res.title.clone();
                }
                self.analyzed_title = Some(res.title);
                self.analyzed_formats = res.formats;
                self.selected_format_idx = 0;
                self.analyze_error = None;
                self.analyze_rx = None;
            }
            Ok(Err(err)) => {
                self.analyze_error = Some(err);
                self.analyze_rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.analyze_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    fn pick_new_download_folder(&mut self) {
        let initial = PathBuf::from(&self.new_download_dir);
        let (tx, rx) = mpsc::channel();
        self.new_download_folder_rx = Some(rx);
        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            if initial.exists() {
                dialog = dialog.set_directory(&initial);
            }
            if let Some(picked) = dialog.pick_folder() {
                let _ = tx.send(picked);
            }
        });
    }

    fn poll_new_download_folder(&mut self) {
        let Some(rx) = &self.new_download_folder_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(path) => {
                self.new_download_dir = path.to_string_lossy().into_owned();
                self.new_download_folder_rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.new_download_folder_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    fn start_new_download(&mut self, queue_only: bool) {
        if self.store.settings.internet_access_granted != Some(true) {
            self.store
                .record_action("[NET] Internet access required. Allow internet access first.");
            if self.store.settings.internet_access_granted.is_none() {
                self.new_download_open = false;
            }
            return;
        }

        let url = self.new_download_url.trim().to_owned();
        if url.is_empty() {
            return;
        }

        let id = self.store.user_data.next_download_id;
        self.store.user_data.next_download_id += 1;

        let format_spec = self
            .analyzed_formats
            .get(self.selected_format_idx)
            .map(|f| f.format_spec.clone());
        let custom_name = self.new_download_filename.trim().to_owned();
        let custom_opt = if custom_name.is_empty() {
            None
        } else {
            Some(custom_name.clone())
        };
        let category = if format_spec.as_deref() == Some("ba/b") {
            Category::Musics
        } else {
            detect_category(&url, custom_opt.as_deref())
        };
        let output_dir = if self.new_download_dir.trim().is_empty() {
            self.store.settings.download_dir.clone()
        } else {
            self.new_download_dir.trim().to_owned()
        };
        let temp_dir = PathBuf::from(&self.store.settings.temp_dir)
            .join(format!("dl_{id}"))
            .to_string_lossy()
            .into_owned();
        let title = if !custom_name.is_empty() {
            custom_name
        } else {
            self.analyzed_title
                .clone()
                .unwrap_or_else(|| url.clone())
        };

        let mut item = DownloadItem {
            id,
            url: url.clone(),
            title,
            output_dir,
            temp_dir,
            format_spec,
            custom_filename: custom_opt,
            filename: None,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0.0,
            status: if queue_only {
                DownloadStatus::Queued
            } else {
                DownloadStatus::Downloading
            },
            error_message: None,
            category,
            elapsed_secs: 0.0,
            smooth_progress: 0.0,
            active_started_at: None,
        };

        if !queue_only {
            let segments = self.store.settings.segments_per_download;
            self.dm_start(&mut item, segments);
            if !self.open_download_windows.contains(&id) {
                self.open_download_windows.push(id);
            }
            self.popup_topmost_until
                .insert(id, Instant::now() + Duration::from_millis(450));
            self.store.record_action(format!("[START] {url}"));
        } else {
            self.store.record_action(format!("[QUEUED] {url}"));
        }

        self.store.user_data.downloads.insert(0, item);
        self.selected_download_id = Some(id);
        self.store.mark_dirty();

        self.new_download_url.clear();
        self.new_download_filename.clear();
        self.format_dropdown_open = false;
        self.new_download_open = false;
        if queue_only {
            self.store.set_category(Category::Queues);
        } else if self.store.user_data.selected_category == Category::Finished {
            self.store.set_category(Category::All);
        }
        self.active_view = ActiveView::Downloads;
    }

    fn tick_queue_scheduler(&mut self) {
        if !self.queue_running {
            return;
        }
        let max_conc = self.store.settings.max_concurrent_downloads.max(1) as usize;
        let segments = self.store.settings.segments_per_download;
        while self.dm_active_count() < max_conc {
            let next_idx = self
                .store
                .user_data
                .downloads
                .iter()
                .rposition(|d| d.status == DownloadStatus::Queued);
            let Some(idx) = next_idx else {
                self.queue_running = false;
                break;
            };
            let item = &mut self.store.user_data.downloads[idx];
            let id = item.id;
            self.download_manager.lock().unwrap().start(item, segments);
            if !self.open_download_windows.contains(&id) {
                self.open_download_windows.push(id);
            }
            self.store.mark_dirty();
        }
    }

    fn material_text_input(
        ui: &mut egui::Ui,
        value: &mut String,
        hint: &str,
        width: f32,
        p: &ThemePalette,
    ) -> egui::Response {
        let mut inner_resp = None;
        let input_bg = if p.mode == crate::theme::ThemeMode::Dark {
            Color32::from_rgb(10, 11, 15)
        } else {
            Color32::from_rgb(228, 234, 244)
        };
        Frame::NONE
            .fill(input_bg)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width((width - 24.0).max(100.0));
                let r = ui.add(
                    TextEdit::singleline(value)
                        .hint_text(hint)
                        .frame(false)
                        .desired_width(ui.available_width())
                        .font(FontId::proportional(13.0))
                        .text_color(p.text_primary),
                );
                inner_resp = Some(r);
            });
        inner_resp.unwrap()
    }

    fn title_menu_button(
        ui: &mut egui::Ui,
        label: &str,
        is_open: bool,
        p: &ThemePalette,
    ) -> egui::Response {
        let font = FontId::proportional(12.5);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
        let desired = Vec2::new(galley.size().x + 14.0, 24.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered() || is_open);
        let bg = if is_open {
            p.bg_active
        } else {
            lerp_color(Color32::TRANSPARENT, p.bg_hover, hov_t)
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        }

        let text_color = if is_open {
            p.accent_primary
        } else {
            lerp_color(p.text_muted, p.text_primary, hov_t)
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, text_color);

        resp.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn macos_traffic_button(
        ui: &mut egui::Ui,
        is_close: bool,
    ) -> egui::Response {
        let desired = Vec2::new(15.0, 15.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
        let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
        let radius = (6.4 - prs_t * 0.6).max(4.5);

        let base = if is_close {
            Color32::from_rgb(255, 95, 87)
        } else {
            Color32::from_rgb(254, 188, 46)
        };
        let fill = if prs_t > 0.2 {
            lerp_color(base, Color32::BLACK, 0.18)
        } else {
            base
        };
        let c = rect.center();
        ui.painter().circle_filled(c, radius, fill);
        ui.painter().circle_stroke(
            c,
            radius,
            Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)),
        );

        if hov_t > 0.15 {
            let icon_col = Color32::from_rgba_unmultiplied(
                48,
                16,
                16,
                (hov_t * 215.0).round() as u8,
            );
            let s = Stroke::new(1.35_f32, icon_col);
            if is_close {
                ui.painter()
                    .line_segment([Pos2::new(c.x - 2.6, c.y - 2.6), Pos2::new(c.x + 2.6, c.y + 2.6)], s);
                ui.painter()
                    .line_segment([Pos2::new(c.x + 2.6, c.y - 2.6), Pos2::new(c.x - 2.6, c.y + 2.6)], s);
            } else {
                ui.painter()
                    .line_segment([Pos2::new(c.x - 3.0, c.y), Pos2::new(c.x + 3.0, c.y)], s);
            }
        }

        resp.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn small_inline_button(
        ui: &mut egui::Ui,
        label: &str,
        highlight: bool,
        p: &ThemePalette,
    ) -> egui::Response {
        let font = FontId::proportional(12.0);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
        let desired = Vec2::new(galley.size().x + 20.0, 28.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
        let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
        let draw_rect = rect.shrink(prs_t * 1.0);

        let base_bg = if highlight { p.accent_soft } else { p.bg_toolbar };
        let bg = lerp_color(lerp_color(base_bg, p.bg_hover, hov_t), p.bg_active, prs_t);
        ui.painter().rect_filled(draw_rect, CornerRadius::same(13), bg);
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

    fn fixed_inline_button(
        ui: &mut egui::Ui,
        label: &str,
        width: f32,
        highlight: bool,
        p: &ThemePalette,
    ) -> egui::Response {
        let font = FontId::proportional(11.5);
        let desired = Vec2::new(width, 26.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
        let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
        let draw_rect = rect.shrink(prs_t * 1.0);

        let base_bg = if highlight { p.accent_soft } else { p.bg_toolbar };
        let mut bg = lerp_color(lerp_color(base_bg, p.bg_hover, hov_t), p.bg_active, prs_t);
        let is_remove = label == "Remove";
        if is_remove && hov_t > 0.01 {
            let glow = Color32::from_rgba_unmultiplied(
                p.status_err.r(),
                p.status_err.g(),
                p.status_err.b(),
                (56.0 * hov_t) as u8,
            );
            bg = lerp_color(bg, glow, 0.85);
        }

        ui.painter().rect_filled(draw_rect, CornerRadius::same(13), bg);
        ui.painter().text(
            draw_rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            if is_remove && hov_t > 0.01 {
                lerp_color(p.text_primary, p.status_err, hov_t)
            } else if highlight {
                p.accent_primary
            } else {
                p.text_primary
            },
        );

        resp.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn action_button(
        ui: &mut egui::Ui,
        action: ToolbarAction,
        active: bool,
        colored_toolbar: bool,
        width: f32,
        p: &ThemePalette,
    ) -> egui::Response {
        let desired = Vec2::new(width.max(66.0), 34.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
        let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
        let draw_rect = rect.shrink(prs_t * 1.2);

        let btn_tint = if colored_toolbar {
            match action {
                ToolbarAction::NewDownload => Some(p.accent_primary),
                ToolbarAction::Resume => Some(p.status_ok),
                ToolbarAction::Settings => Some(match p.mode {
                    crate::theme::ThemeMode::Dark | crate::theme::ThemeMode::System => {
                        Color32::from_rgb(148, 166, 238)
                    }
                    crate::theme::ThemeMode::Light => Color32::from_rgb(76, 98, 196),
                }),
                _ => None,
            }
        } else if active || action.is_accent() {
            Some(p.accent_primary)
        } else {
            None
        };

        let base_bg = if let Some(tint) = btn_tint {
            Color32::from_rgba_unmultiplied(
                tint.r(),
                tint.g(),
                tint.b(),
                if active { 42 } else { 22 },
            )
        } else {
            p.bg_surface
        };
        let mut bg = lerp_color(lerp_color(base_bg, p.bg_hover, hov_t), p.bg_active, prs_t);
        if action == ToolbarAction::Delete && hov_t > 0.01 {
            let glow = Color32::from_rgba_unmultiplied(
                p.status_err.r(),
                p.status_err.g(),
                p.status_err.b(),
                (56.0 * hov_t) as u8,
            );
            bg = lerp_color(bg, glow, 0.85);
        }

        ui.painter().rect_filled(draw_rect, CornerRadius::same(14), bg);

        let fg = if action == ToolbarAction::Delete && hov_t > 0.01 {
            lerp_color(p.text_primary, p.status_err, hov_t)
        } else if let Some(tint) = btn_tint {
            tint
        } else {
            lerp_color(p.text_primary, p.accent_primary, hov_t * 0.45)
        };
        let font = FontId::proportional(11.0);
        let galley = ui
            .painter()
            .layout_no_wrap(action.label().to_owned(), font.clone(), fg);
        let icon_w = 12.0;
        let gap = 5.0;
        let total_w = icon_w + gap + galley.size().x;
        let start_x = draw_rect.center().x - total_w * 0.5;

        draw_toolbar_icon(
            ui.painter(),
            Pos2::new(start_x + icon_w * 0.5, draw_rect.center().y),
            action,
            fg,
        );
        ui.painter().text(
            Pos2::new(start_x + icon_w + gap, draw_rect.center().y),
            Align2::LEFT_CENTER,
            action.label(),
            font,
            fg,
        );

        resp.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn category_item_button(
        ui: &mut egui::Ui,
        category: Category,
        selected: bool,
        count: usize,
        p: &ThemePalette,
    ) -> egui::Response {
        let desired = Vec2::new(ui.available_width(), 29.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
        let prs_t = anim_press(ui.ctx(), resp.id, resp.is_pointer_button_down_on());
        let draw_rect = rect.shrink(prs_t * 1.0);

        let base_bg = if selected {
            p.accent_soft
        } else {
            Color32::TRANSPARENT
        };
        let fade_target = Color32::from_rgba_unmultiplied(
            p.bg_hover.r(),
            p.bg_hover.g(),
            p.bg_hover.b(),
            175,
        );
        let bg = lerp_color(lerp_color(base_bg, fade_target, hov_t), p.bg_active, prs_t);

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(draw_rect, CornerRadius::same(14), bg);
        }
        if selected {
            let bar = Rect::from_min_size(
                Pos2::new(draw_rect.left() + 4.0, draw_rect.top() + 7.0),
                Vec2::new(3.0, draw_rect.height() - 14.0),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(2), p.accent_primary);
        }

        let icon_color = if selected {
            p.accent_primary
        } else {
            lerp_color(p.text_muted, p.text_primary, hov_t)
        };
        draw_category_icon(
            ui.painter(),
            Pos2::new(draw_rect.left() + 18.0, draw_rect.center().y),
            category,
            icon_color,
        );

        let text_color = if selected {
            p.accent_primary
        } else {
            lerp_color(p.text_primary, p.accent_primary, hov_t * 0.35)
        };
        ui.painter().text(
            Pos2::new(draw_rect.left() + 32.0, draw_rect.center().y),
            Align2::LEFT_CENTER,
            category.label(),
            FontId::proportional(12.5),
            text_color,
        );

        if count > 0 {
            ui.painter().text(
                Pos2::new(draw_rect.right() - 10.0, draw_rect.center().y),
                Align2::RIGHT_CENTER,
                format!("{count}"),
                FontId::monospace(10.5),
                if selected {
                    p.accent_primary
                } else {
                    p.text_muted
                },
            );
        }

        resp.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn render_title_bar(&mut self, ctx: &egui::Context) {
        let p = self.palette();
        let top_corners = CornerRadius {
            nw: WINDOW_CORNER_RADIUS,
            ne: WINDOW_CORNER_RADIUS,
            sw: 0,
            se: 0,
        };

        egui::TopBottomPanel::top("custom_title_bar")
            .exact_height(TITLE_BAR_HEIGHT)
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().rect_filled(rect, top_corners, p.bg_toolbar);
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left(), rect.bottom()),
                        Pos2::new(rect.right(), rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, p.border_subtle),
                );

                let logo_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + 14.0, rect.center().y - 10.0),
                    Vec2::splat(20.0),
                );
                self.paint_app_logo(ui.painter(), logo_rect, &p);

                let menu_start_x = logo_rect.right() + 10.0;
                let mut left_end_x = menu_start_x;
                let menu_bar_rect = Rect::from_min_max(
                    Pos2::new(menu_start_x, rect.top() + 5.0),
                    Pos2::new(rect.right() - 80.0, rect.bottom() - 5.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(menu_bar_rect), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for (idx, menu) in TopMenu::ALL.iter().copied().enumerate() {
                            let is_open = self.open_menu == Some(menu);
                            let resp = Self::title_menu_button(ui, menu.label(), is_open, &p);
                            self.menu_anchor_rects[idx] = resp.rect;

                            if resp.clicked() {
                                self.open_menu = if is_open { None } else { Some(menu) };
                            } else if resp.hovered() && self.open_menu.is_some() && !is_open {
                                self.open_menu = Some(menu);
                            }
                        }

                        ui.add_space(6.0);
                        let (s_rect, s_resp) =
                            ui.allocate_exact_size(Vec2::new(78.0, 24.0), Sense::click());
                        self.search_anchor_rect = s_rect;
                        let s_hov =
                            anim_hover(ui.ctx(), s_resp.id, s_resp.hovered() || self.search_open);
                        let s_prs =
                            anim_press(ui.ctx(), s_resp.id, s_resp.is_pointer_button_down_on());
                        let s_draw = s_rect.shrink(s_prs * 1.0);
                        let s_bg = if self.search_open {
                            p.bg_active
                        } else {
                            lerp_color(p.bg_surface, p.bg_hover, s_hov)
                        };
                        ui.painter().rect_filled(s_draw, CornerRadius::same(12), s_bg);
                        let s_fg = if self.search_open {
                            p.accent_primary
                        } else {
                            lerp_color(p.text_muted, p.text_primary, s_hov)
                        };
                        draw_search_icon(
                            ui.painter(),
                            Pos2::new(s_draw.left() + 13.0, s_draw.center().y),
                            s_fg,
                        );
                        ui.painter().text(
                            Pos2::new(s_draw.left() + 24.0, s_draw.center().y),
                            Align2::LEFT_CENTER,
                            "Search",
                            FontId::proportional(11.5),
                            s_fg,
                        );
                        if s_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.search_open = !self.search_open;
                        }

                        left_end_x = s_rect.right() + 8.0;
                    });
                });

                // macOS-style traffic light dots (Close & Minimize, no Maximize)
                let right_controls_rect = Rect::from_min_max(
                    Pos2::new(rect.right() - 62.0, rect.top()),
                    Pos2::new(rect.right() - 14.0, rect.bottom()),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(right_controls_rect), |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if Self::macos_traffic_button(ui, true).clicked() {
                            self.minimize_to_tray(ctx);
                        }
                        if Self::macos_traffic_button(ui, false).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });

                let title_left = left_end_x;
                let title_right = right_controls_rect.left() - 8.0;
                if title_right > title_left + 120.0 {
                    ui.painter().text(
                        Pos2::new((title_left + title_right) * 0.5, rect.center().y),
                        Align2::CENTER_CENTER,
                        "Stable Download Manager",
                        FontId::proportional(12.5),
                        p.text_muted,
                    );
                }

                let drag_rect = Rect::from_min_max(
                    Pos2::new(left_end_x, rect.top()),
                    Pos2::new(right_controls_rect.left(), rect.bottom()),
                );
                let drag_resp =
                    ui.interact(drag_rect, ui.id().with("title_drag"), Sense::click_and_drag());
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    self.open_menu = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            });
    }

    fn render_search_popover(&mut self, ctx: &egui::Context) {
        let t = anim_expand(ctx, egui::Id::new("search_pop_anim"), self.search_open);
        if t <= 0.02 {
            return;
        }
        let p = self.palette();
        let pos = Pos2::new(
            self.search_anchor_rect.left(),
            self.search_anchor_rect.bottom() + 6.0 - (1.0 - t) * 8.0,
        );
        let area_resp = egui::Area::new(egui::Id::new("search_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(p.bg_elevated)
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(65),
                    })
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(300.0);
                        ui.horizontal(|ui| {
                            let r = Self::material_text_input(
                                ui,
                                &mut self.search_query,
                                "Search downloaded files or URLs...",
                                232.0,
                                &p,
                            );
                            r.request_focus();
                            if Self::small_inline_button(ui, "Clear", false, &p).clicked() {
                                self.search_query.clear();
                                self.search_open = false;
                            }
                        });
                    });
            });

        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(click_pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if !area_resp.response.rect.contains(click_pos)
                    && !self.search_anchor_rect.contains(click_pos)
                {
                    self.search_open = false;
                }
            }
        }
    }

    fn render_dropdown_menu(&mut self, ctx: &egui::Context) {
        let Some(menu) = self.open_menu else {
            return;
        };
        let p = self.palette();
        let idx = TopMenu::ALL.iter().position(|m| *m == menu).unwrap_or(0);
        let anchor = self.menu_anchor_rects[idx];
        let popup_pos = Pos2::new(anchor.left(), anchor.bottom() + 4.0);

        let area_resp = egui::Area::new(egui::Id::new("top_menu_dropdown"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(p.bg_elevated)
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(65),
                    })
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_width(196.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for &item in menu.items() {
                            let desired = Vec2::new(190.0, 28.0);
                            let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
                            let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
                            if hov_t > 0.01 {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(7),
                                    lerp_color(Color32::TRANSPARENT, p.bg_hover, hov_t),
                                );
                            }
                            ui.painter().text(
                                Pos2::new(rect.left() + 10.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                item,
                                FontId::proportional(12.5),
                                lerp_color(p.text_primary, p.accent_primary, hov_t * 0.5),
                            );
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.open_menu = None;
                                match item {
                                    "Exit" => {
                                        self.really_exit.store(true, Ordering::SeqCst);
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                    "New Download" => self.open_new_download_modal(),
                                    "Start Queue" => {
                                        self.queue_running = true;
                                        self.tick_queue_scheduler();
                                        self.store.record_action("[QUEUE] Started");
                                    }
                                    "Stop Queue" => {
                                        self.queue_running = false;
                                        self.store.record_action("[QUEUE] Stopped");
                                    }
                                    "Settings" => self.active_view = ActiveView::Settings,
                                    "Browser Extensions" => {
                                        self.active_view = ActiveView::BrowserExtensions
                                    }
                                    "Stop All" => {
                                        self.queue_running = false;
                                        self.download_manager
                                            .lock()
                                            .unwrap()
                                            .stop_all(&mut self.store.user_data.downloads);
                                        self.store.record_action("[CMD] Stop All");
                                        self.store.mark_dirty();
                                    }
                                    "Delete" => {
                                        if let Some(sel) = self.selected_download_id {
                                            self.delete_confirm_id = Some(sel);
                                        }
                                    }
                                    "Documentation" => {
                                        self.help_modal = Some(HelpModal::Documentation);
                                    }
                                    "Keyboard Shortcuts" => {
                                        self.help_modal = Some(HelpModal::Shortcuts);
                                    }
                                    "Check for Updates" => {
                                        self.help_modal = Some(HelpModal::Updates);
                                        if !self.store.settings.github_repo.trim().is_empty()
                                            && self.update_check_rx.is_none()
                                        {
                                            self.update_status = None;
                                            self.update_check_rx = Some(check_github_update_async(
                                                self.store.settings.github_repo.clone(),
                                            ));
                                        }
                                    }
                                    "About" => {
                                        self.help_modal = Some(HelpModal::About);
                                    }
                                    _ => {
                                        self.store.record_action(format!("[MENU] {item}"));
                                    }
                                }
                            }
                        }
                    });
            });

        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                let inside_dropdown = area_resp.response.rect.contains(pos);
                let inside_menu_bar = self.menu_anchor_rects.iter().any(|r| r.contains(pos));
                if !inside_dropdown && !inside_menu_bar {
                    self.open_menu = None;
                }
            }
        }
    }

    fn show_universal_modal(
        ctx: &egui::Context,
        id: &str,
        max_width: f32,
        p: &ThemePalette,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        let t = anim_expand(ctx, egui::Id::new(format!("{id}_anim")), true);
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new(format!("{id}_backdrop")))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_rect, _resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::same(WINDOW_CORNER_RADIUS),
                    Color32::from_rgba_unmultiplied(
                        p.glass_backdrop.r(),
                        p.glass_backdrop.g(),
                        p.glass_backdrop.b(),
                        ((p.glass_backdrop.a() as f32) * t) as u8,
                    ),
                );
            });

        let y_offset = (1.0 - t) * 14.0;
        egui::Window::new(id)
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, y_offset))
            .fixed_size(Vec2::new(max_width.min(screen.width() - 48.0), 0.0))
            .frame(
                Frame::NONE
                    .fill(p.bg_elevated)
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(75),
                    })
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, add_contents);
    }

    fn poll_update_tasks(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.update_check_rx {
            match rx.try_recv() {
                Ok(Ok(info)) => {
                    let current = env!("CARGO_PKG_VERSION");
                    let latest_clean = info.latest_version.trim_start_matches('v');
                    if latest_clean.is_empty() {
                        self.update_status = Some((
                            "Could not detect latest version. Please try again.".to_owned(),
                            true,
                        ));
                    } else if latest_clean != current {
                        self.update_status = Some((
                            format!(
                                "New version available: v{latest_clean} (current v{current})"
                            ),
                            false,
                        ));
                    } else {
                        self.update_status = Some((
                            format!("You are up to date (v{current})"),
                            false,
                        ));
                    }
                    self.update_info = Some(info);
                    self.update_check_rx = None;
                }
                Ok(Err(err)) => {
                    self.update_status = Some((err, true));
                    self.update_check_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_check_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.update_apply_rx {
            let mut finished = false;
            loop {
                match rx.try_recv() {
                    Ok(UpdateApplyEvent::Progress { stage, fraction }) => {
                        self.update_apply_progress = Some((stage, fraction));
                    }
                    Ok(UpdateApplyEvent::Done(Ok(msg))) => {
                        let restarting = msg.contains("Restarting");
                        self.update_status = Some((msg, false));
                        self.update_apply_progress = None;
                        finished = true;
                        if restarting {
                            self.store.flush_now();
                            self.really_exit.store(true, Ordering::SeqCst);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        break;
                    }
                    Ok(UpdateApplyEvent::Done(Err(err))) => {
                        self.update_status = Some((err, true));
                        self.update_apply_progress = None;
                        finished = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.update_apply_progress = None;
                        finished = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            if finished {
                self.update_apply_rx = None;
            }
        }
    }

    fn render_help_modal(&mut self, ctx: &egui::Context) {
        self.poll_update_tasks(ctx);
        let Some(kind) = self.help_modal else {
            return;
        };
        let p = self.palette();
        let width = match kind {
            HelpModal::Documentation => 560.0,
            HelpModal::Updates => 520.0,
            HelpModal::Shortcuts | HelpModal::About => 460.0,
        };

        Self::show_universal_modal(ctx, "help_modal", width, &p, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;

            match kind {
                HelpModal::Documentation => {
                    ui.label(
                        egui::RichText::new("Documentation")
                            .font(FontId::proportional(16.0))
                            .strong()
                            .color(p.accent_primary),
                    );
                    ui.separator();
                    let sections: [(&str, &str); 4] = [
                        (
                            "1. Downloading Videos & Files",
                            "Click New Download (Ctrl+N) and paste a YouTube, Facebook, Instagram, or direct file link. Choose quality/format, customize the filename or save directory, and click Start Download.",
                        ),
                        (
                            "2. Browser Extensions (Brave, Chrome, Zen, Firefox)",
                            "Open Browser Extensions from the sidebar or Tools menu to auto-install the extension. Once installed, you get a native Download button on YouTube, Facebook, and Instagram videos plus automatic file download capture.",
                        ),
                        (
                            "3. Queues, Speed Limits & Categories",
                            "Downloads are automatically organized into Videos, Musics, Compressed, Programs, Pictures, and Document. Use Add to Queue and Start Queue / Stop Queue to control batch downloads, or set a speed limit in MB/s or Mbps.",
                        ),
                        (
                            "4. Right-Click, Tray & Auto-Shutdown",
                            "Right-click any download row to Pause, Resume, Open Folder, Copy URL, view Download Properties, or Delete. Closing the main window minimizes to the system tray; you can also enable automatic Windows shutdown when large downloads finish.",
                        ),
                    ];
                    egui::ScrollArea::vertical()
                        .max_height(430.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;
                            for (hdr, body) in sections {
                                ui.label(
                                    egui::RichText::new(hdr)
                                        .font(FontId::proportional(13.0))
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    egui::RichText::new(body)
                                        .font(FontId::proportional(12.0))
                                        .color(p.text_muted),
                                );
                            }
                        });
                }
                HelpModal::Shortcuts => {
                    ui.label(
                        egui::RichText::new("Keyboard Shortcuts")
                            .font(FontId::proportional(16.0))
                            .strong()
                            .color(p.accent_primary),
                    );
                    ui.separator();
                    let shortcuts: [(&str, &str); 6] = [
                        ("Ctrl + N", "Open New Download dialog"),
                        ("Ctrl + F", "Toggle Search downloads popover"),
                        ("Ctrl + ,", "Open Settings"),
                        ("Space", "Pause / Resume selected download"),
                        ("Delete", "Delete selected download"),
                        ("Esc", "Close active modal or search"),
                    ];
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (keys, desc) in shortcuts {
                        ui.horizontal(|ui| {
                            Frame::NONE
                                .fill(p.accent_soft)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(9, 4))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(keys)
                                            .font(FontId::monospace(11.0))
                                            .color(p.accent_primary),
                                    );
                                });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(desc)
                                            .font(FontId::proportional(12.0))
                                            .color(p.text_primary),
                                    );
                                },
                            );
                        });
                    }
                }
                HelpModal::Updates => {
                    ui.label(
                        egui::RichText::new("Check for Updates")
                            .font(FontId::proportional(16.0))
                            .strong()
                            .color(p.accent_primary),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "Current Version: v{}",
                            env!("CARGO_PKG_VERSION"),
                        ))
                        .font(FontId::proportional(12.5))
                        .color(p.text_primary),
                    );

                    if self.update_check_rx.is_some() {
                        ui.label(
                            egui::RichText::new("Checking for updates...")
                                .font(FontId::proportional(12.0))
                                .color(p.status_warn),
                        );
                    } else if self.update_apply_rx.is_some() {
                        let (stage, frac) = self
                            .update_apply_progress
                            .clone()
                            .unwrap_or_else(|| ("Downloading update...".to_owned(), 0.05));
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&stage)
                                    .font(FontId::proportional(12.0))
                                    .color(p.accent_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{:.0}%",
                                            (frac * 100.0).clamp(0.0, 100.0)
                                        ))
                                        .font(FontId::proportional(11.5))
                                        .color(p.text_muted),
                                    );
                                },
                            );
                        });
                        let (bar_r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 5.0),
                            Sense::hover(),
                        );
                        draw_animated_progress_bar(ui, bar_r, frac, true, p.accent_primary, &p);
                    } else if let Some((msg, is_err)) = &self.update_status {
                        ui.label(
                            egui::RichText::new(msg)
                                .font(FontId::proportional(12.0))
                                .color(if *is_err { p.status_err } else { p.status_ok }),
                        );
                    }

                    if let Some(info) = self.update_info.clone() {
                        let current = env!("CARGO_PKG_VERSION");
                        let latest_clean = info.latest_version.trim_start_matches('v');
                        if !latest_clean.is_empty() && latest_clean != current {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("v{latest_clean}"))
                                        .font(FontId::proportional(14.0))
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if Self::small_inline_button(ui, "Cancel", false, &p)
                                            .clicked()
                                        {
                                            self.help_modal = None;
                                        }
                                        if let (Some(dl_url), Some(asset_name)) = (
                                            info.download_url.clone(),
                                            info.asset_name.clone(),
                                        ) {
                                            if Self::small_inline_button(
                                                ui,
                                                "Download",
                                                true,
                                                &p,
                                            )
                                            .clicked()
                                                && self.update_apply_rx.is_none()
                                            {
                                                self.update_apply_rx =
                                                    Some(apply_github_update_async(
                                                        dl_url,
                                                        asset_name,
                                                        self.store.settings.temp_dir.clone(),
                                                    ));
                                            }
                                        }
                                    },
                                );
                            });
                        }
                    }

                    ui.horizontal(|ui| {
                        if Self::small_inline_button(ui, "Check Again", false, &p).clicked()
                            && self.update_check_rx.is_none()
                        {
                            self.update_status = None;
                            self.update_check_rx = Some(check_github_update_async(
                                self.store.settings.github_repo.clone(),
                            ));
                        }
                    });
                }
                HelpModal::About => {
                    ui.horizontal(|ui| {
                        let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        draw_logo(ui.painter(), logo_r, &p);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("Stable Download Manager")
                                    .font(FontId::proportional(16.0))
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "Version v{}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .font(FontId::proportional(12.5))
                                .color(p.accent_primary),
                            );
                        });
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            "Local-first desktop download manager with YouTube, Facebook, Instagram, and direct file support, browser extensions for Chromium & Firefox engines, and GitHub release updates.",
                        )
                        .font(FontId::proportional(12.0))
                        .color(p.text_muted),
                    );
                    ui.label(
                        egui::RichText::new("Built with Rust · eframe / egui · yt-dlp")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                }
            }

            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if Self::small_inline_button(ui, "Close", false, &p).clicked() {
                    self.help_modal = None;
                }
            });
        });
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();
        let (ctrl_n, ctrl_f, ctrl_comma, esc, space, del) = ctx.input(|i| {
            (
                i.modifiers.ctrl && i.key_pressed(egui::Key::N),
                i.modifiers.ctrl && i.key_pressed(egui::Key::F),
                i.modifiers.ctrl && i.key_pressed(egui::Key::Comma),
                i.key_pressed(egui::Key::Escape),
                !typing && i.key_pressed(egui::Key::Space),
                !typing && i.key_pressed(egui::Key::Delete),
            )
        });

        if ctrl_n {
            self.open_new_download_modal();
        } else if ctrl_f {
            self.search_open = !self.search_open;
        } else if ctrl_comma {
            self.active_view = ActiveView::Settings;
        } else if esc {
            self.open_menu = None;
            self.search_open = false;
            self.format_dropdown_open = false;
            self.new_download_open = false;
            self.properties_modal_id = None;
            self.delete_confirm_id = None;
            self.help_modal = None;
        } else if del {
            if let Some(sel) = self.selected_download_id {
                self.delete_confirm_id = Some(sel);
            }
        } else if space {
            if let Some(sel_id) = self.selected_download_id {
                let segments = self.store.settings.segments_per_download;
                if let Some(item) = self
                    .store
                    .user_data
                    .downloads
                    .iter_mut()
                    .find(|d| d.id == sel_id)
                {
                    if item.status == DownloadStatus::Downloading {
                        self.download_manager.lock().unwrap().stop(item);
                    } else if item.status != DownloadStatus::Completed {
                        self.download_manager.lock().unwrap().start(item, segments);
                    }
                    self.store.mark_dirty();
                }
            }
        }
    }

    fn render_internet_permission_modal(&mut self, ctx: &egui::Context) {
        if self.store.settings.internet_access_granted.is_some() {
            return;
        }
        let p = self.palette();
        Self::show_universal_modal(ctx, "internet_permission_modal", 460.0, &p, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.label(
                egui::RichText::new("Internet Access Permission")
                    .font(FontId::proportional(16.0))
                    .strong()
                    .color(p.accent_primary),
            );
            ui.separator();
            ui.label(
                egui::RichText::new(
                    "Stable Download Manager needs internet access to analyze links and download videos or files.",
                )
                .font(FontId::proportional(13.0))
                .color(p.text_primary),
            );
            ui.label(
                egui::RichText::new(
                    "Your choice is saved locally and can be changed anytime in Settings.",
                )
                .font(FontId::proportional(12.0))
                .color(p.text_muted),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if Self::small_inline_button(ui, "Allow Internet Access", true, &p).clicked() {
                    self.store.settings.internet_access_granted = Some(true);
                    self.store.record_action("[NET] Internet access granted");
                    self.store.flush_now();
                }
                if Self::small_inline_button(ui, "Deny", false, &p).clicked() {
                    self.store.settings.internet_access_granted = Some(false);
                    self.store.record_action("[NET] Internet access denied");
                    self.store.flush_now();
                }
            });
        });
    }

    fn render_new_download_modal(&mut self, ctx: &egui::Context) {
        self.poll_new_download_folder();
        self.poll_analyze();
        if !self.new_download_open {
            return;
        }
        let p = self.palette();
        let mut dropdown_anchor = Rect::NOTHING;

        Self::show_universal_modal(ctx, "new_download_modal", 660.0, &p, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;

            // Header with logo badge, title, and close dot
            ui.horizontal(|ui| {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                draw_logo(ui.painter(), logo_rect, &p);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        egui::RichText::new("New Download")
                            .font(FontId::proportional(16.0))
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.label(
                        egui::RichText::new("YouTube, Facebook, Instagram, or direct file link")
                            .font(FontId::proportional(11.5))
                            .color(p.text_muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    if Self::macos_traffic_button(ui, true).clicked() {
                        self.format_dropdown_open = false;
                        self.new_download_open = false;
                    }
                });
            });

            // Card 1: Source URL & Link Analysis
            Frame::NONE
                .fill(p.bg_surface)
                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        egui::RichText::new("Source URL")
                            .font(FontId::proportional(12.0))
                            .strong()
                            .color(p.accent_primary),
                    );
                    ui.horizontal(|ui| {
                        let btn_reserve = 178.0;
                        let input_w = (ui.available_width() - btn_reserve).max(200.0);
                        let resp = Self::material_text_input(
                            ui,
                            &mut self.new_download_url,
                            "https://www.youtube.com/watch?v=... or https://...",
                            input_w,
                            &p,
                        );
                        if resp.changed() {
                            let trimmed = self.new_download_url.trim().to_owned();
                            if self.new_download_filename.trim().is_empty() {
                                if let Some(seg) = trimmed.split('?').next().and_then(|s| s.rsplit('/').next()) {
                                    if seg.contains('.') && seg.len() > 3 && seg.len() < 120 {
                                        self.new_download_filename = seg.to_owned();
                                    }
                                }
                            }
                            if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                                && trimmed != self.last_analyzed_url
                                && trimmed.len() > 14
                            {
                                self.trigger_analyze();
                            }
                        }
                        if Self::small_inline_button(ui, "Paste", true, &p).clicked() {
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                if let Ok(text) = cb.get_text() {
                                    self.new_download_url = text.trim().to_owned();
                                    if self.new_download_filename.trim().is_empty() {
                                        if let Some(seg) = self.new_download_url.split('?').next().and_then(|s| s.rsplit('/').next()) {
                                            if seg.contains('.') && seg.len() > 3 && seg.len() < 120 {
                                                self.new_download_filename = seg.to_owned();
                                            }
                                        }
                                    }
                                    self.trigger_analyze();
                                }
                            }
                        }
                        if Self::small_inline_button(ui, "Analyze", false, &p).clicked() {
                            self.trigger_analyze();
                        }
                    });

                    if self.analyze_rx.is_some() {
                        ui.label(
                            egui::RichText::new("Analyzing link and fetching available formats...")
                                .font(FontId::proportional(12.0))
                                .color(p.status_warn),
                        );
                    } else if let Some(err) = &self.analyze_error {
                        ui.label(
                            egui::RichText::new(format!("Analyze error: {err}"))
                                .font(FontId::proportional(11.5))
                                .color(p.status_err),
                        );
                    } else if let Some(title) = &self.analyzed_title {
                        ui.label(
                            egui::RichText::new(format!("Detected: {title}"))
                                .font(FontId::proportional(12.0))
                                .color(p.status_ok),
                        );
                    }
                });

            // Card 2: Quality, Filename & Destination
            Frame::NONE
                .fill(p.bg_surface)
                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;

                    if !self.analyzed_formats.is_empty() {
                        ui.label(
                            egui::RichText::new("Quality / Format")
                                .font(FontId::proportional(12.0))
                                .strong()
                                .color(p.accent_primary),
                        );
                        let selected_label = self
                            .analyzed_formats
                            .get(self.selected_format_idx)
                            .map(|f| f.label.as_str())
                            .unwrap_or("Select format");
                        let desired = Vec2::new(ui.available_width(), 36.0);
                        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
                        dropdown_anchor = rect;

                        let hov_t = anim_hover(
                            ui.ctx(),
                            resp.id,
                            resp.hovered() || self.format_dropdown_open,
                        );
                        let bg = lerp_color(p.bg_elevated, p.bg_hover, hov_t);
                        let border = if self.format_dropdown_open {
                            p.accent_primary
                        } else {
                            lerp_color(p.border_subtle, p.border_highlight, hov_t)
                        };
                        ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(10),
                            Stroke::new(1.0_f32, border),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            Pos2::new(rect.left() + 14.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            selected_label,
                            FontId::proportional(13.0),
                            p.text_primary,
                        );
                        ui.painter().text(
                            Pos2::new(rect.right() - 14.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            if self.format_dropdown_open { "^" } else { "v" },
                            FontId::monospace(11.5),
                            p.text_muted,
                        );
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.format_dropdown_open = !self.format_dropdown_open;
                        }
                    }

                    ui.label(
                        egui::RichText::new("Save as (optional custom filename)")
                            .font(FontId::proportional(12.0))
                            .color(p.text_muted),
                    );
                    Self::material_text_input(
                        ui,
                        &mut self.new_download_filename,
                        "Leave empty to use auto-detected name",
                        ui.available_width(),
                        &p,
                    );

                    ui.label(
                        egui::RichText::new("Save to directory")
                            .font(FontId::proportional(12.0))
                            .color(p.text_muted),
                    );
                    ui.horizontal(|ui| {
                        let input_w = (ui.available_width() - 104.0).max(200.0);
                        Self::material_text_input(
                            ui,
                            &mut self.new_download_dir,
                            "Destination folder...",
                            input_w,
                            &p,
                        );
                        if Self::small_inline_button(ui, "Browse...", false, &p).clicked() {
                            self.pick_new_download_folder();
                        }
                    });
                });

            // Footer action buttons
            ui.horizontal(|ui| {
                if Self::small_inline_button(ui, "Cancel", false, &p).clicked() {
                    self.format_dropdown_open = false;
                    self.new_download_open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if Self::small_inline_button(ui, "Start Download", true, &p).clicked() {
                        self.start_new_download(false);
                    }
                    if Self::small_inline_button(ui, "Add to Queue", false, &p).clicked() {
                        self.start_new_download(true);
                    }
                });
            });
        });

        // Custom Material floating dropdown for Quality / Format
        if self.format_dropdown_open && !self.analyzed_formats.is_empty() && dropdown_anchor.is_positive() {
            let popup_pos = Pos2::new(dropdown_anchor.left(), dropdown_anchor.bottom() + 4.0);
            let popup_w = dropdown_anchor.width();
            let area_resp = egui::Area::new(egui::Id::new("custom_format_dropdown"))
                .order(egui::Order::Tooltip)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    Frame::NONE
                        .fill(p.bg_elevated)
                        .stroke(Stroke::new(1.0_f32, p.border_highlight))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width((popup_w - 12.0).max(200.0));
                            egui::ScrollArea::vertical()
                                .max_height(210.0)
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    for (idx, opt) in self.analyzed_formats.iter().enumerate() {
                                        let is_sel = idx == self.selected_format_idx;
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), 30.0),
                                            Sense::click(),
                                        );
                                        let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
                                        let bg = if is_sel {
                                            p.accent_soft
                                        } else {
                                            lerp_color(Color32::TRANSPARENT, p.bg_hover, hov_t)
                                        };
                                        if bg != Color32::TRANSPARENT {
                                            ui.painter().rect_filled(r, CornerRadius::same(7), bg);
                                        }
                                        ui.painter().text(
                                            Pos2::new(r.left() + 10.0, r.center().y),
                                            Align2::LEFT_CENTER,
                                            &opt.label,
                                            FontId::proportional(12.5),
                                            if is_sel {
                                                p.accent_primary
                                            } else {
                                                p.text_primary
                                            },
                                        );
                                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                            self.selected_format_idx = idx;
                                            self.format_dropdown_open = false;
                                        }
                                    }
                                });
                        });
                });

            if ctx.input(|i| i.pointer.any_pressed()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    if !area_resp.response.rect.contains(pos) && !dropdown_anchor.contains(pos) {
                        self.format_dropdown_open = false;
                    }
                }
            }
        }
    }

    fn render_properties_modal(&mut self, ctx: &egui::Context) {
        let Some(prop_id) = self.properties_modal_id else {
            return;
        };
        let Some(item) = self
            .store
            .user_data
            .downloads
            .iter()
            .find(|d| d.id == prop_id)
            .cloned()
        else {
            self.properties_modal_id = None;
            return;
        };

        let p = self.palette();
        Self::show_universal_modal(ctx, "download_properties_modal", 520.0, &p, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                egui::RichText::new("Download Properties")
                    .font(FontId::proportional(15.5))
                    .strong()
                    .color(p.accent_primary),
            );
            ui.separator();

            let display_name = item.filename.as_deref().unwrap_or(&item.title);
            let rows: [(&str, String); 8] = [
                ("File Name:", display_name.to_owned()),
                ("URL:", item.url.clone()),
                ("Category:", item.category.label().to_owned()),
                ("Status:", item.status.label().to_owned()),
                (
                    "File Size:",
                    if item.total_bytes > 0 {
                        format!(
                            "{} / {}",
                            format_bytes(item.downloaded_bytes),
                            format_bytes(item.total_bytes)
                        )
                    } else {
                        format_bytes(item.downloaded_bytes)
                    },
                ),
                ("Time Taken:", format_duration(item.current_elapsed_secs())),
                ("Save Directory:", item.output_dir.clone()),
                (
                    "Format:",
                    item.format_spec
                        .clone()
                        .unwrap_or_else(|| "Auto".to_owned()),
                ),
            ];

            for (k, v) in rows {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(115.0, 20.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(k)
                                    .font(FontId::proportional(12.0))
                                    .color(p.text_muted),
                            );
                        },
                    );
                    ui.label(
                        egui::RichText::new(v)
                            .font(FontId::proportional(12.0))
                            .color(p.text_primary),
                    );
                });
            }

            if let Some(err) = &item.error_message {
                ui.label(
                    egui::RichText::new(format!("Error: {err}"))
                        .font(FontId::proportional(11.5))
                        .color(p.status_err),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if Self::small_inline_button(ui, "Open Folder", true, &p).clicked() {
                    open_download_folder(&item.output_dir, item.filename.as_deref());
                }
                if Self::small_inline_button(ui, "Close", false, &p).clicked() {
                    self.properties_modal_id = None;
                }
            });
        });
    }

    fn render_delete_confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(del_id) = self.delete_confirm_id else {
            return;
        };
        let Some(item) = self
            .store
            .user_data
            .downloads
            .iter()
            .find(|d| d.id == del_id)
            .cloned()
        else {
            self.delete_confirm_id = None;
            return;
        };

        let p = self.palette();
        Self::show_universal_modal(ctx, "delete_confirm_modal", 460.0, &p, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.label(
                egui::RichText::new("Delete Download")
                    .font(FontId::proportional(15.5))
                    .strong()
                    .color(p.status_err),
            );
            ui.separator();

            let name = item.filename.as_deref().unwrap_or(&item.title);
            ui.label(
                egui::RichText::new(format!("Remove \"{name}\"?"))
                    .font(FontId::proportional(12.5))
                    .color(p.text_primary),
            );
            ui.label(
                egui::RichText::new(
                    "Choose whether to remove only from the list or also delete the downloaded file from disk.",
                )
                .font(FontId::proportional(11.5))
                .color(p.text_muted),
            );

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if Self::small_inline_button(ui, "Delete List Only", true, &p).clicked() {
                    self.remove_download_entry(del_id, false);
                    self.delete_confirm_id = None;
                }
                if Self::small_inline_button(ui, "Delete File & List", false, &p).clicked() {
                    self.remove_download_entry(del_id, true);
                    self.delete_confirm_id = None;
                }
                if Self::small_inline_button(ui, "Cancel", false, &p).clicked() {
                    self.delete_confirm_id = None;
                }
            });
        });
    }

    fn remove_download_entry(&mut self, id: u64, delete_file: bool) {
        if let Some(pos) = self.store.user_data.downloads.iter().position(|d| d.id == id) {
            let mut item = self.store.user_data.downloads.remove(pos);
            self.dm_stop(&mut item);
            self.open_download_windows.retain(|&w| w != id);
            if self.selected_download_id == Some(id) {
                self.selected_download_id = None;
            }
            if delete_file {
                match delete_downloaded_file(&item) {
                    Ok(()) => self
                        .store
                        .record_action(format!("[DELETE+FILE] {}", item.title)),
                    Err(e) => self.store.record_action(format!("[ERR] {e}")),
                }
            } else {
                self.store.record_action(format!("[DELETE] {}", item.title));
            }
            self.store.mark_dirty();
        }
    }

    fn render_action_buttons(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let count = ToolbarAction::ALL.len() as f32;
        let spacing = 6.0;
        let avail = ui.available_width();
        let btn_w = ((avail - spacing * (count - 1.0)) / count).max(66.0);

        let colored = self.store.settings.colored_toolbar;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            for action in ToolbarAction::ALL {
                let is_active = (action == ToolbarAction::Settings
                    && self.active_view == ActiveView::Settings)
                    || (action == ToolbarAction::StartQueue && self.queue_running);
                if Self::action_button(ui, action, is_active, colored, btn_w, &p).clicked() {
                    match action {
                        ToolbarAction::NewDownload => self.open_new_download_modal(),
                        ToolbarAction::Resume => {
                            if let Some(sel_id) = self.selected_download_id {
                                let segments = self.store.settings.segments_per_download;
                                let resumed_title = self
                                    .store
                                    .user_data
                                    .downloads
                                    .iter_mut()
                                    .find(|d| d.id == sel_id)
                                    .and_then(|item| {
                                        if matches!(
                                            item.status,
                                            DownloadStatus::Paused
                                                | DownloadStatus::Error
                                                | DownloadStatus::Queued
                                        ) {
                                            self.download_manager.lock().unwrap().start(item, segments);
                                            Some(item.title.clone())
                                        } else {
                                            None
                                        }
                                    });
                                if let Some(title) = resumed_title {
                                    self.store.record_action(format!("[RESUME] {title}"));
                                }
                            }
                        }
                        ToolbarAction::Pause => {
                            if let Some(sel_id) = self.selected_download_id {
                                let stopped_title = self
                                    .store
                                    .user_data
                                    .downloads
                                    .iter_mut()
                                    .find(|d| d.id == sel_id)
                                    .map(|item| {
                                        self.download_manager.lock().unwrap().stop(item);
                                        item.title.clone()
                                    });
                                if let Some(title) = stopped_title {
                                    self.store.record_action(format!("[STOP] {title}"));
                                    self.store.mark_dirty();
                                }
                            }
                        }
                        ToolbarAction::StartQueue => {
                            self.queue_running = true;
                            self.tick_queue_scheduler();
                            self.store.record_action("[QUEUE] Queue started");
                        }
                        ToolbarAction::StopQueue => {
                            self.queue_running = false;
                            self.store.record_action("[QUEUE] Queue stopped");
                        }
                        ToolbarAction::Queue => {
                            if let Some(sel_id) = self.selected_download_id {
                                let queued_title = self
                                    .store
                                    .user_data
                                    .downloads
                                    .iter_mut()
                                    .find(|d| d.id == sel_id)
                                    .and_then(|item| {
                                        if item.status == DownloadStatus::Paused
                                            || item.status == DownloadStatus::Error
                                        {
                                            item.status = DownloadStatus::Queued;
                                            Some(item.title.clone())
                                        } else {
                                            None
                                        }
                                    });
                                if let Some(title) = queued_title {
                                    self.store.record_action(format!("[QUEUED] {title}"));
                                    self.store.mark_dirty();
                                }
                            } else {
                                self.store.set_category(Category::Queues);
                                self.active_view = ActiveView::Downloads;
                            }
                        }
                        ToolbarAction::StopAll => {
                            self.queue_running = false;
                            self.download_manager.lock().unwrap().stop_all(&mut self.store.user_data.downloads);
                            self.store.record_action("[CMD] Stop All");
                            self.store.mark_dirty();
                        }
                        ToolbarAction::Delete => {
                            if let Some(sel_id) = self.selected_download_id {
                                self.delete_confirm_id = Some(sel_id);
                            }
                        }
                        ToolbarAction::Settings => {
                            self.active_view = match self.active_view {
                                ActiveView::Settings => ActiveView::Downloads,
                                _ => ActiveView::Settings,
                            };
                        }
                    }
                }
            }
        });
    }

    fn count_for_category(&self, cat: Category) -> usize {
        self.store
            .user_data
            .downloads
            .iter()
            .filter(|d| match cat {
                Category::All | Category::Main | Category::History => true,
                Category::Unfinished => d.status != DownloadStatus::Completed,
                Category::Finished => d.status == DownloadStatus::Completed,
                Category::Queues => d.status == DownloadStatus::Queued,
                other => d.category == other,
            })
            .count()
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui, height: f32) {
        let p = self.palette();
        Frame::NONE
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(SIDEBAR_WIDTH - 20.0);
                ui.set_height((height - 20.0).max(120.0));
                ui.spacing_mut().item_spacing.y = 3.0;

                ui.label(
                    egui::RichText::new("Categories")
                        .font(FontId::proportional(11.5))
                        .strong()
                        .color(p.text_muted),
                );
                ui.add_space(2.0);
                for cat in Category::PRIMARY {
                    let selected = self.store.user_data.selected_category == cat
                        && self.active_view == ActiveView::Downloads;
                    let cnt = self.count_for_category(cat);
                    if Self::category_item_button(ui, cat, selected, cnt, &p).clicked() {
                        self.active_view = ActiveView::Downloads;
                        self.store.set_category(cat);
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.label(
                    egui::RichText::new("Status")
                        .font(FontId::proportional(11.5))
                        .strong()
                        .color(p.text_muted),
                );
                ui.add_space(2.0);
                for cat in Category::STATUS {
                    let selected = self.store.user_data.selected_category == cat
                        && self.active_view == ActiveView::Downloads;
                    let cnt = self.count_for_category(cat);
                    if Self::category_item_button(ui, cat, selected, cnt, &p).clicked() {
                        self.active_view = ActiveView::Downloads;
                        self.store.set_category(cat);
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.label(
                    egui::RichText::new("Integration")
                        .font(FontId::proportional(11.5))
                        .strong()
                        .color(p.text_muted),
                );
                ui.add_space(2.0);
                let ext_selected = self.active_view == ActiveView::BrowserExtensions;
                let desired = Vec2::new(ui.available_width(), 29.0);
                let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
                let hov_t = anim_hover(ui.ctx(), resp.id, resp.hovered());
                let bg = if ext_selected {
                    p.accent_soft
                } else {
                    lerp_color(Color32::TRANSPARENT, p.bg_hover, hov_t)
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, CornerRadius::same(14), bg);
                }
                ui.painter().text(
                    Pos2::new(rect.left() + 12.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    "Browser Extensions",
                    FontId::proportional(12.0),
                    if ext_selected {
                        p.accent_primary
                    } else {
                        p.text_primary
                    },
                );
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.active_view = ActiveView::BrowserExtensions;
                }
            });
    }

    fn render_downloads_view(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let selected_cat = self.store.user_data.selected_category;
        let query_lower = self.search_query.trim().to_ascii_lowercase();
        let segments = self.store.settings.segments_per_download;

        let total_size = ui.available_size();
        let right_w = (total_size.x - SIDEBAR_WIDTH - 18.0).max(200.0);
        let pane_h = total_size.y.max(200.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(SIDEBAR_WIDTH, pane_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.render_sidebar(ui, pane_h);
                },
            );

            ui.add_space(10.0);

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, pane_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(right_w);
                    Frame::NONE
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width((right_w - 28.0).max(160.0));
                            ui.set_height((pane_h - 28.0).max(160.0));

                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(selected_cat.label())
                                        .font(FontId::proportional(14.5))
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (sync_rect, sync_resp) = ui.allocate_exact_size(
                                            Vec2::splat(20.0),
                                            Sense::hover(),
                                        );
                                        draw_sync_icon(
                                            ui,
                                            sync_rect.center(),
                                            self.store.sync_state,
                                            &p,
                                        );
                                        let tip = match self.store.sync_state {
                                            SyncState::Synced => "Synced",
                                            SyncState::Pending => "Syncing...",
                                            SyncState::Saving => "Saving...",
                                            SyncState::Error => "Sync Error",
                                        };
                                        sync_resp.on_hover_text(tip);
                                    },
                                );
                            });

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(8.0);

                            let filtered: Vec<DownloadItem> = self
                                .store
                                .user_data
                                .downloads
                                .iter()
                                .filter(|d| {
                                    let cat_ok = match selected_cat {
                                        Category::All | Category::Main | Category::History => true,
                                        Category::Unfinished => {
                                            d.status != DownloadStatus::Completed
                                        }
                                        Category::Finished => d.status == DownloadStatus::Completed,
                                        Category::Queues => d.status == DownloadStatus::Queued,
                                        other => d.category == other,
                                    };
                                    if !cat_ok {
                                        return false;
                                    }
                                    if query_lower.is_empty() {
                                        return true;
                                    }
                                    d.title.to_ascii_lowercase().contains(&query_lower)
                                        || d.url.to_ascii_lowercase().contains(&query_lower)
                                        || d.filename
                                            .as_deref()
                                            .unwrap_or("")
                                            .to_ascii_lowercase()
                                            .contains(&query_lower)
                                })
                                .cloned()
                                .collect();

                            let mut action_to_run: Option<(u64, &str)> = None;

                            if filtered.is_empty() {
                                let avail = ui.available_size();
                                ui.allocate_ui_with_layout(
                                    avail,
                                    egui::Layout::centered_and_justified(egui::Direction::TopDown),
                                    |ui| {
                                        ui.vertical_centered(|ui| {
                                            ui.add_space(((avail.y - 68.0) * 0.5).max(16.0));
                                            let msg = if !query_lower.is_empty() {
                                                "No downloads match your search."
                                            } else {
                                                "No downloads in this category yet."
                                            };
                                            ui.label(
                                                egui::RichText::new(msg)
                                                    .font(FontId::proportional(13.5))
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(10.0);
                                            if Self::small_inline_button(
                                                ui,
                                                "+ New Download",
                                                true,
                                                &p,
                                            )
                                            .clicked()
                                            {
                                                self.open_new_download_modal();
                                            }
                                        });
                                    },
                                );
                            } else {
                                // Column header row aligned with the list items below
                                ui.allocate_ui_with_layout(
                                    Vec2::new(ui.available_width(), 22.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        let hdr_w = ui.available_width();
                                        let left_hdr_w = (hdr_w - 492.0).max(110.0);
                                        let (name_hdr, _) = ui.allocate_exact_size(
                                            Vec2::new(left_hdr_w, 20.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().text(
                                            Pos2::new(name_hdr.left() + 10.0, name_hdr.center().y),
                                            Align2::LEFT_CENTER,
                                            "Name",
                                            FontId::proportional(11.5),
                                            p.text_muted,
                                        );

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                let (act_hdr, _) = ui.allocate_exact_size(
                                                    Vec2::new(140.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().text(
                                                    Pos2::new(
                                                        act_hdr.center().x,
                                                        act_hdr.center().y,
                                                    ),
                                                    Align2::CENTER_CENTER,
                                                    "Actions",
                                                    FontId::proportional(11.5),
                                                    p.text_muted,
                                                );

                                                let (spd_hdr, _) = ui.allocate_exact_size(
                                                    Vec2::new(76.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().text(
                                                    Pos2::new(spd_hdr.right(), spd_hdr.center().y),
                                                    Align2::RIGHT_CENTER,
                                                    "Speed",
                                                    FontId::proportional(11.5),
                                                    p.text_muted,
                                                );

                                                let (time_hdr, _) = ui.allocate_exact_size(
                                                    Vec2::new(54.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().text(
                                                    Pos2::new(
                                                        time_hdr.right(),
                                                        time_hdr.center().y,
                                                    ),
                                                    Align2::RIGHT_CENTER,
                                                    "Time",
                                                    FontId::proportional(11.5),
                                                    p.text_muted,
                                                );

                                                let (sz_hdr, _) = ui.allocate_exact_size(
                                                    Vec2::new(70.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().text(
                                                    Pos2::new(sz_hdr.right(), sz_hdr.center().y),
                                                    Align2::RIGHT_CENTER,
                                                    "Size",
                                                    FontId::proportional(11.5),
                                                    p.text_muted,
                                                );

                                                let (comp_hdr, _) = ui.allocate_exact_size(
                                                    Vec2::new(100.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().text(
                                                    Pos2::new(
                                                        comp_hdr.left(),
                                                        comp_hdr.center().y,
                                                    ),
                                                    Align2::LEFT_CENTER,
                                                    "Completion",
                                                    FontId::proportional(11.5),
                                                    p.text_muted,
                                                );
                                            },
                                        );
                                    },
                                );
                                ui.add_space(4.0);

                                egui::ScrollArea::vertical()
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 6.0;
                                        for item in &filtered {
                                            let is_selected =
                                                self.selected_download_id == Some(item.id);
                                            let mut info_rect = Rect::NOTHING;

                                            Frame::NONE
                                                .fill(if is_selected {
                                                    p.accent_soft
                                                } else {
                                                    p.bg_elevated
                                                })
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if is_selected {
                                                        p.accent_primary
                                                    } else {
                                                        p.border_subtle
                                                    },
                                                ))
                                                .corner_radius(CornerRadius::same(10))
                                                .inner_margin(Margin::symmetric(10, 7))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        // Fixed right-side column width + extra breathing gap before Completion bar
                                                        let row_w = ui.available_width();
                                                        let right_controls_w = 492.0;
                                                        let left_w =
                                                            (row_w - right_controls_w).max(110.0);

                                                        let left_resp = ui.allocate_ui_with_layout(
                                                            Vec2::new(left_w, 26.0),
                                                            egui::Layout::left_to_right(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                let (icon_rect, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::splat(22.0),
                                                                        Sense::hover(),
                                                                    );
                                                                ui.painter().rect_filled(
                                                                    icon_rect,
                                                                    CornerRadius::same(6),
                                                                    p.accent_soft,
                                                                );
                                                                draw_category_icon(
                                                                    ui.painter(),
                                                                    icon_rect.center(),
                                                                    item.category,
                                                                    p.accent_primary,
                                                                );

                                                                ui.add_space(4.0);
                                                                let title_text = item
                                                                    .filename
                                                                    .as_deref()
                                                                    .unwrap_or(&item.title);
                                                                ui.add_sized(
                                                                    Vec2::new(
                                                                        (left_w - 32.0).max(80.0),
                                                                        20.0,
                                                                    ),
                                                                    egui::Label::new(
                                                                        egui::RichText::new(
                                                                            title_text,
                                                                        )
                                                                        .font(
                                                                            FontId::proportional(
                                                                                12.5,
                                                                            ),
                                                                        )
                                                                        .strong()
                                                                        .color(p.text_primary),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                            },
                                                        );
                                                        info_rect = left_resp.response.rect;

                                                        // Center-right: fixed-width columns so progress bar never shifts
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                ui.spacing_mut().item_spacing.x =
                                                                    6.0;
                                                                if Self::fixed_inline_button(
                                                                    ui, "Remove", 66.0, false, &p,
                                                                )
                                                                .clicked()
                                                                {
                                                                    action_to_run =
                                                                        Some((item.id, "delete"));
                                                                }

                                                                if item.status
                                                                    == DownloadStatus::Downloading
                                                                {
                                                                    if Self::fixed_inline_button(
                                                                        ui, "Stop", 68.0, false, &p,
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        action_to_run = Some((
                                                                            item.id, "stop",
                                                                        ));
                                                                    }
                                                                } else if item.status
                                                                    == DownloadStatus::Completed
                                                                {
                                                                    if Self::fixed_inline_button(
                                                                        ui, "Open", 68.0, true, &p,
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        action_to_run = Some((
                                                                            item.id, "open",
                                                                        ));
                                                                    }
                                                                } else if Self::fixed_inline_button(
                                                                    ui, "Resume", 68.0, true, &p,
                                                                )
                                                                .clicked()
                                                                {
                                                                    action_to_run =
                                                                        Some((item.id, "resume"));
                                                                }

                                                                // Fixed-width speed (exact size, painted so it never expands)
                                                                let (speed_rect, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::new(76.0, 22.0),
                                                                        Sense::hover(),
                                                                    );
                                                                ui.painter().text(
                                                                    Pos2::new(
                                                                        speed_rect.right(),
                                                                        speed_rect.center().y,
                                                                    ),
                                                                    Align2::RIGHT_CENTER,
                                                                    format_speed(item.speed_bps),
                                                                    FontId::proportional(11.5),
                                                                    p.accent_primary,
                                                                );

                                                                // Fixed-width time duration
                                                                let (dur_rect, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::new(54.0, 22.0),
                                                                        Sense::hover(),
                                                                    );
                                                                ui.painter().text(
                                                                    Pos2::new(
                                                                        dur_rect.right(),
                                                                        dur_rect.center().y,
                                                                    ),
                                                                    Align2::RIGHT_CENTER,
                                                                    format_duration(
                                                                        item.current_elapsed_secs(),
                                                                    ),
                                                                    FontId::proportional(11.5),
                                                                    p.text_muted,
                                                                );

                                                                // Fixed-width file size
                                                                let size_str =
                                                                    if item.total_bytes > 0 {
                                                                        format_bytes(
                                                                            item.total_bytes,
                                                                        )
                                                                    } else {
                                                                        format_bytes(
                                                                            item.downloaded_bytes,
                                                                        )
                                                                    };
                                                                let (size_rect, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::new(70.0, 22.0),
                                                                        Sense::hover(),
                                                                    );
                                                                ui.painter().text(
                                                                    Pos2::new(
                                                                        size_rect.right(),
                                                                        size_rect.center().y,
                                                                    ),
                                                                    Align2::RIGHT_CENTER,
                                                                    size_str,
                                                                    FontId::proportional(11.5),
                                                                    p.text_muted,
                                                                );

                                                                // Sleek thin line progress indicator at exact fixed X
                                                                let frac = item.progress_fraction();
                                                                let (bar_rect, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::new(100.0, 3.0),
                                                                        Sense::hover(),
                                                                    );
                                                                let bar_col = match item.status {
                                                                    DownloadStatus::Downloading => {
                                                                        p.accent_primary
                                                                    }
                                                                    DownloadStatus::Paused
                                                                    | DownloadStatus::Queued => {
                                                                        p.status_warn
                                                                    }
                                                                    DownloadStatus::Completed => {
                                                                        p.status_ok
                                                                    }
                                                                    DownloadStatus::Error => {
                                                                        p.status_err
                                                                    }
                                                                };
                                                                draw_animated_progress_bar(
                                                                    ui,
                                                                    bar_rect,
                                                                    frac,
                                                                    item.status
                                                                        == DownloadStatus::Downloading,
                                                                    bar_col,
                                                                    &p,
                                                                );
                                                            },
                                                        );
                                                    });
                                                });

                                            let row_interact = ui.interact(
                                                info_rect,
                                                ui.id().with(("dl_row", item.id)),
                                                Sense::click(),
                                            );
                                            if row_interact.clicked() {
                                                self.selected_download_id = Some(item.id);
                                            }
                                            if row_interact.double_clicked() {
                                                self.properties_modal_id = Some(item.id);
                                            }
                                            row_interact.context_menu(|ui| {
                                                ui.set_min_width(170.0);
                                                if item.status == DownloadStatus::Downloading {
                                                    if ui.button("Pause / Stop").clicked() {
                                                        action_to_run = Some((item.id, "stop"));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Open Progress Window").clicked() {
                                                        action_to_run = Some((item.id, "window"));
                                                        ui.close_menu();
                                                    }
                                                } else if item.status != DownloadStatus::Completed
                                                    && ui.button("Resume Download").clicked()
                                                {
                                                    action_to_run = Some((item.id, "resume"));
                                                    ui.close_menu();
                                                }
                                                if ui.button("Open Folder").clicked() {
                                                    action_to_run = Some((item.id, "open"));
                                                    ui.close_menu();
                                                }
                                                if ui.button("Copy URL").clicked() {
                                                    if let Ok(mut cb) = arboard::Clipboard::new() {
                                                        let _ = cb.set_text(item.url.clone());
                                                    }
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                if ui.button("Properties...").clicked() {
                                                    self.properties_modal_id = Some(item.id);
                                                    ui.close_menu();
                                                }
                                                if ui.button("Delete...").clicked() {
                                                    self.delete_confirm_id = Some(item.id);
                                                    ui.close_menu();
                                                }
                                            });
                                        }
                                    });
                            }

                            if let Some((id, act)) = action_to_run {
                                self.selected_download_id = Some(id);
                                match act {
                                    "stop" => {
                                        let stopped_title = self
                                            .store
                                            .user_data
                                            .downloads
                                            .iter_mut()
                                            .find(|d| d.id == id)
                                            .map(|item| {
                                                self.download_manager.lock().unwrap().stop(item);
                                                item.title.clone()
                                            });
                                        if let Some(title) = stopped_title {
                                            self.store.record_action(format!("[STOP] {title}"));
                                            self.store.mark_dirty();
                                        }
                                    }
                                    "resume" => {
                                        let resumed_title = self
                                            .store
                                            .user_data
                                            .downloads
                                            .iter_mut()
                                            .find(|d| d.id == id)
                                            .map(|item| {
                                                self.download_manager.lock().unwrap().start(item, segments);
                                                item.title.clone()
                                            });
                                        if let Some(title) = resumed_title {
                                            if !self.open_download_windows.contains(&id) {
                                                self.open_download_windows.push(id);
                                            }
                                            self.store.record_action(format!("[RESUME] {title}"));
                                        }
                                    }
                                    "window" => {
                                        if !self.open_download_windows.contains(&id) {
                                            self.open_download_windows.push(id);
                                        }
                                    }
                                    "open" => {
                                        if let Some(item) = self
                                            .store
                                            .user_data
                                            .downloads
                                            .iter()
                                            .find(|d| d.id == id)
                                        {
                                            open_download_folder(
                                                &item.output_dir,
                                                item.filename.as_deref(),
                                            );
                                        }
                                    }
                                    "delete" => {
                                        self.delete_confirm_id = Some(id);
                                    }
                                    _ => {}
                                }
                            }
                        });
                },
            );
        });
    }

    fn render_download_popups(&mut self, ctx: &egui::Context) {
        let p = self.palette();
        let segments = self.store.settings.segments_per_download;
        let ids = self.open_download_windows.clone();

        let mut to_close = Vec::new();
        let mut to_stop = Vec::new();
        let mut to_resume = Vec::new();
        let mut to_open_folder: Option<(String, Option<String>)> = None;

        // 1. Drain commands from deferred popup threads & sync state
        if let Ok(mut sh) = self.popup_shared.lock() {
            sh.main_ctx = Some(ctx.clone());
            for cmd in sh.cmds.drain(..) {
                match cmd {
                    PopupCmd::Close(id) => to_close.push(id),
                    PopupCmd::Stop(id) => to_stop.push(id),
                    PopupCmd::Resume(id) => to_resume.push(id),
                    PopupCmd::OpenFolder(d, f) => to_open_folder = Some((d, f)),
                }
            }
            if sh.settings_dirty {
                let prev_sd = self.store.settings.shutdown_on_finish;
                self.store.settings.speed_limit_enabled = sh.speed_limit_enabled;
                self.store.settings.speed_limit_value = sh.speed_limit_value;
                self.store.settings.speed_limit_mbps = sh.speed_limit_mbps;
                self.store.settings.shutdown_on_finish = sh.shutdown_on_finish;
                if !prev_sd && sh.shutdown_on_finish {
                    crate::downloader::prompt_admin_permission_if_needed();
                }
                sh.settings_dirty = false;
                self.store.mark_dirty();
            } else {
                sh.speed_limit_enabled = self.store.settings.speed_limit_enabled;
                sh.speed_limit_value = self.store.settings.speed_limit_value;
                sh.speed_limit_mbps = self.store.settings.speed_limit_mbps;
                sh.shutdown_on_finish = self.store.settings.shutdown_on_finish;
            }
            sh.palette = p;
            sh.items.clear();
            for &id in &ids {
                if let Some(item) = self.store.user_data.downloads.iter().find(|d| d.id == id) {
                    sh.items.insert(id, item.clone());
                } else {
                    to_close.push(id);
                }
            }
            sh.topmost_until = self.popup_topmost_until.clone();
        }

        let monitor_sz = ctx.input(|i| i.viewport().monitor_size);
        let main_outer = ctx.input(|i| i.viewport().outer_rect);

        // 2. Register independent deferred viewports so minimizing main window never stalls them
        for (idx, dl_id) in ids.iter().copied().enumerate() {
            let offset = (idx as f32) * 24.0;
            let (init_pos, is_mini, is_topmost) = {
                let mut sh = self.popup_shared.lock().unwrap();
                let pos = *sh.positions.entry(dl_id).or_insert_with(|| {
                    main_outer
                        .map(|r| Pos2::new(r.center().x - 270.0 + offset, r.center().y - 102.0 + offset))
                        .unwrap_or(Pos2::new(260.0 + offset, 180.0 + offset))
                });
                let mini = sh.mini_mode.contains(&dl_id);
                let top = mini
                    || sh
                        .topmost_until
                        .get(&dl_id)
                        .map(|u| Instant::now() < *u)
                        .unwrap_or(false);
                (pos, mini, top)
            };
            let mini_pos = monitor_sz
                .map(|m| Pos2::new((m.x - 308.0).max(16.0), (m.y - 96.0).max(16.0)))
                .unwrap_or(Pos2::new(960.0, 620.0));

            let vp_id = egui::ViewportId::from_hash_of(("dl_popup_win", dl_id));
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Download Progress")
                .with_inner_size(if is_mini { [292.0, 44.0] } else { [540.0, 178.0] })
                .with_resizable(false)
                .with_maximize_button(false)
                .with_position(if is_mini { mini_pos } else { init_pos })
                .with_decorations(false)
                .with_transparent(true);
            if is_topmost {
                builder = builder.with_window_level(egui::WindowLevel::AlwaysOnTop);
            }

            let shared_cl = Arc::clone(&self.popup_shared);
            ctx.show_viewport_deferred(vp_id, builder, move |vp_ctx, _class| {
                render_deferred_popup(vp_ctx, dl_id, mini_pos, &shared_cl);
            });
        }

        for id in to_close {
            self.open_download_windows.retain(|&x| x != id);
            self.popup_topmost_until.remove(&id);
            self.rounded_popups.remove(&id);
        }
        let now = Instant::now();
        self.popup_topmost_until.retain(|_, until| now < *until);
        for &id in &to_stop {
            let stopped_title = self
                .store
                .user_data
                .downloads
                .iter_mut()
                .find(|d| d.id == id)
                .map(|item| {
                    self.download_manager.lock().unwrap().stop(item);
                    item.title.clone()
                });
            if let Some(title) = stopped_title {
                self.store.record_action(format!("[STOP] {title}"));
                self.store.mark_dirty();
            }
        }
        for &id in &to_resume {
            let resumed_title = self
                .store
                .user_data
                .downloads
                .iter_mut()
                .find(|d| d.id == id)
                .map(|item| {
                    self.download_manager.lock().unwrap().start(item, segments);
                    item.title.clone()
                });
            if let Some(title) = resumed_title {
                self.store.record_action(format!("[RESUME] {title}"));
            }
        }
        if let Ok(mut sh) = self.popup_shared.lock() {
            for &id in &self.open_download_windows {
                if let Some(item) = self.store.user_data.downloads.iter().find(|d| d.id == id) {
                    sh.items.insert(id, item.clone());
                }
            }
        }
        if !to_stop.is_empty() || !to_resume.is_empty() || self.dm_has_active() {
            for &dl_id in &self.open_download_windows {
                let vp_id = egui::ViewportId::from_hash_of(("dl_popup_win", dl_id));
                ctx.request_repaint_of(vp_id);
            }
        }
        if let Some((dir, fname)) = to_open_folder {
            open_download_folder(&dir, fname.as_deref());
        }
    }
}

#[derive(Clone)]
enum PopupCmd {
    Close(u64),
    Stop(u64),
    Resume(u64),
    OpenFolder(String, Option<String>),
}

struct PopupSharedState {
    main_ctx: Option<egui::Context>,
    vp_ctxs: HashMap<u64, egui::Context>,
    bg_tx: Option<mpsc::Sender<PopupCmd>>,
    segments: u32,
    items: HashMap<u64, DownloadItem>,
    pending_completed: Vec<String>,
    palette: ThemePalette,
    topmost_until: HashMap<u64, Instant>,
    mini_mode: HashSet<u64>,
    options_tab: HashSet<u64>,
    positions: HashMap<u64, Pos2>,
    rounded: HashSet<u64>,
    speed_limit_enabled: bool,
    speed_limit_value: u32,
    speed_limit_mbps: bool,
    shutdown_on_finish: bool,
    settings_dirty: bool,
    cmds: Vec<PopupCmd>,
}

impl Default for PopupSharedState {
    fn default() -> Self {
        Self {
            main_ctx: None,
            vp_ctxs: HashMap::new(),
            bg_tx: None,
            segments: 8,
            items: HashMap::new(),
            pending_completed: Vec::new(),
            palette: ThemePalette::for_mode(crate::theme::ThemeMode::Dark),
            topmost_until: HashMap::new(),
            mini_mode: HashSet::new(),
            options_tab: HashSet::new(),
            positions: HashMap::new(),
            rounded: HashSet::new(),
            speed_limit_enabled: false,
            speed_limit_value: 0,
            speed_limit_mbps: false,
            shutdown_on_finish: false,
            settings_dirty: false,
            cmds: Vec::new(),
        }
    }
}

#[cfg(windows)]
fn invalidate_window_by_title(title: &str, skip_if_minimized: bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn RedrawWindow(
            hwnd: isize,
            lprc_update: *const std::ffi::c_void,
            hrgn_update: isize,
            flags: u32,
        ) -> i32;
    }
    const RDW_INVALIDATE: u32 = 0x0001;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd != 0 && IsWindowVisible(hwnd) != 0 {
            if skip_if_minimized && IsIconic(hwnd) != 0 {
                return;
            }
            RedrawWindow(hwnd, std::ptr::null(), 0, RDW_INVALIDATE);
        }
    }
}

fn spawn_download_bg_thread(
    dm: Arc<Mutex<DownloadManager>>,
    shared: Arc<Mutex<PopupSharedState>>,
    bg_rx: mpsc::Receiver<PopupCmd>,
) {
    thread::spawn(move || loop {
        match bg_rx.recv_timeout(Duration::from_millis(33)) {
            Ok(cmd) => {
                let mut cmds = vec![cmd];
                while let Ok(more) = bg_rx.try_recv() {
                    cmds.push(more);
                }
                let mut sh = shared.lock().unwrap();
                let segs = sh.segments.max(1);
                let mut dm_guard = dm.lock().unwrap();
                for c in cmds {
                    match c {
                        PopupCmd::Stop(id) => {
                            if let Some(item) = sh.items.get_mut(&id) {
                                dm_guard.stop(item);
                            }
                            if let Some(vp) = sh.vp_ctxs.get(&id) {
                                vp.request_repaint();
                            }
                        }
                        PopupCmd::Resume(id) => {
                            if let Some(item) = sh.items.get_mut(&id) {
                                dm_guard.start(item, segs);
                            }
                            if let Some(vp) = sh.vp_ctxs.get(&id) {
                                vp.request_repaint();
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(ref mc) = sh.main_ctx {
                    mc.request_repaint_of(egui::ViewportId::ROOT);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        let has_active = {
            let mut dm_guard = dm.lock().unwrap();
            if !dm_guard.has_active() {
                false
            } else {
                let mut sh = shared.lock().unwrap();
                let (_changed, completed) = dm_guard.poll_iter(sh.items.values_mut());
                for item in sh.items.values_mut() {
                    if item.status == DownloadStatus::Downloading {
                        let raw = item.raw_progress_fraction();
                        if raw > item.smooth_progress {
                            item.smooth_progress = raw;
                        }
                    }
                }
                if !completed.is_empty() {
                    sh.pending_completed.extend(completed);
                }
                for &dl_id in sh.items.keys() {
                    if let Some(ref mc) = sh.main_ctx {
                        mc.request_repaint_of(egui::ViewportId::from_hash_of((
                            "dl_popup_win",
                            dl_id,
                        )));
                    }
                    if let Some(vp) = sh.vp_ctxs.get(&dl_id) {
                        vp.request_repaint();
                    }
                }
                if let Some(ref mc) = sh.main_ctx {
                    mc.request_repaint_of(egui::ViewportId::ROOT);
                }
                #[cfg(windows)]
                {
                    invalidate_window_by_title("Stable Download Manager", true);
                    invalidate_window_by_title("Download Progress", false);
                }
                true
            }
        };
        let _ = has_active;
    });
}

fn draw_material_checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: &str,
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    let font = FontId::proportional(11.8);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let desired = Vec2::new(26.0 + galley.size().x + 6.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hov = anim_hover(ui.ctx(), resp.id, resp.hovered());

    let box_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Vec2::splat(16.0),
    );
    if *checked {
        ui.painter()
            .rect_filled(box_rect, CornerRadius::same(4), p.accent_primary);
        let ck_col = if p.mode == crate::theme::ThemeMode::Dark {
            Color32::from_rgb(13, 14, 18)
        } else {
            Color32::WHITE
        };
        let s = Stroke::new(2.0_f32, ck_col);
        ui.painter().line_segment(
            [
                Pos2::new(box_rect.left() + 3.5, box_rect.center().y),
                Pos2::new(box_rect.center().x - 0.8, box_rect.bottom() - 4.0),
            ],
            s,
        );
        ui.painter().line_segment(
            [
                Pos2::new(box_rect.center().x - 0.8, box_rect.bottom() - 4.0),
                Pos2::new(box_rect.right() - 3.2, box_rect.top() + 4.0),
            ],
            s,
        );
    } else {
        let box_bg = lerp_color(p.bg_window, p.bg_hover, hov);
        let box_border = lerp_color(p.text_muted, p.accent_primary, hov);
        ui.painter()
            .rect_filled(box_rect, CornerRadius::same(4), box_bg);
        ui.painter().rect_stroke(
            box_rect,
            CornerRadius::same(4),
            Stroke::new(1.6_f32, box_border),
            StrokeKind::Inside,
        );
    }

    ui.painter().text(
        Pos2::new(box_rect.right() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        p.text_primary,
    );

    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *checked = !*checked;
        changed = true;
    }
    changed
}

fn render_deferred_popup(
    vp_ctx: &egui::Context,
    dl_id: u64,
    mini_pos: Pos2,
    shared: &Arc<Mutex<PopupSharedState>>,
) {
    {
        let mut sh = shared.lock().unwrap();
        sh.vp_ctxs.insert(dl_id, vp_ctx.clone());
    }
    let (
        item_opt,
        p,
        is_topmost,
        is_mini,
        is_opt_tab,
        init_pos,
        already_rounded,
        mut sl_en,
        mut sl_val,
        mut sl_mbps,
        mut shutdown_fin,
    ) = {
        let sh = shared.lock().unwrap();
        let mini = sh.mini_mode.contains(&dl_id);
        let top = mini
            || sh
                .topmost_until
                .get(&dl_id)
                .map(|u| Instant::now() < *u)
                .unwrap_or(false);
        (
            sh.items.get(&dl_id).cloned(),
            sh.palette,
            top,
            mini,
            sh.options_tab.contains(&dl_id),
            sh.positions
                .get(&dl_id)
                .copied()
                .unwrap_or(Pos2::new(260.0, 180.0)),
            sh.rounded.contains(&dl_id),
            sh.speed_limit_enabled,
            sh.speed_limit_value,
            sh.speed_limit_mbps,
            sh.shutdown_on_finish,
        )
    };

    let Some(item) = item_opt else {
        return;
    };

    if vp_ctx.input(|i| i.viewport().close_requested()) {
        vp_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        let mut sh = shared.lock().unwrap();
        sh.cmds.push(PopupCmd::Close(dl_id));
        if let Some(ref mc) = sh.main_ctx {
            mc.request_repaint();
        }
    }
    if is_topmost {
        vp_ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
    }

    #[cfg(windows)]
    if !already_rounded {
        apply_win11_rounded_corners_for_title("Download Progress");
        shared.lock().unwrap().rounded.insert(dl_id);
    }

    if is_mini {
        vp_ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(mini_pos));
        vp_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(292.0, 44.0)));
        vp_ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
        if item.status == DownloadStatus::Downloading {
            vp_ctx.request_repaint_after(Duration::from_millis(8));
        }
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(p.bg_elevated)
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(vp_ctx, |ui| {
                let full_r = ui.max_rect();
                let click_r =
                    ui.interact(full_r, ui.id().with(("mini_expand", dl_id)), Sense::click());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        let name = item.filename.as_deref().unwrap_or(&item.title);
                        ui.add_sized(
                            Vec2::new(165.0, 16.0),
                            egui::Label::new(
                                egui::RichText::new(name)
                                    .font(FontId::proportional(11.0))
                                    .color(p.text_primary),
                            )
                            .truncate(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let pct = (item.progress_fraction() * 100.0).clamp(0.0, 100.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "{pct:.0}% • {}",
                                    format_speed(item.speed_bps)
                                ))
                                .font(FontId::proportional(10.5))
                                .color(p.accent_primary),
                            );
                        });
                    });
                    let (bar_r, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
                    draw_animated_progress_bar(
                        ui,
                        bar_r,
                        item.progress_fraction(),
                        item.status == DownloadStatus::Downloading,
                        p.accent_primary,
                        &p,
                    );
                });
                if click_r
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Click to expand")
                    .clicked()
                {
                    shared.lock().unwrap().mini_mode.remove(&dl_id);
                    vp_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                        540.0, 178.0,
                    )));
                    vp_ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(init_pos));
                }
            });
        return;
    }

    if let Some(outer) = vp_ctx.input(|i| i.viewport().outer_rect) {
        shared.lock().unwrap().positions.insert(dl_id, outer.min);
    }

    let is_dragging_vp = vp_ctx.input(|i| i.pointer.primary_down());
    let vp_focused = vp_ctx.input(|i| i.viewport().focused) == Some(true);
    if item.status == DownloadStatus::Downloading && !is_dragging_vp {
        let interval = if vp_focused { 16 } else { 40 };
        vp_ctx.request_repaint_after(Duration::from_millis(interval));
        if vp_focused {
            if let Some(mc) = shared.lock().unwrap().main_ctx.clone() {
                mc.request_repaint_after(Duration::from_millis(50));
            }
        }
    }

    egui::TopBottomPanel::top(format!("popup_title_{dl_id}"))
        .exact_height(36.0)
        .frame(Frame::NONE)
        .show(vp_ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().rect_filled(
                rect,
                CornerRadius {
                    nw: WINDOW_CORNER_RADIUS,
                    ne: WINDOW_CORNER_RADIUS,
                    sw: 0,
                    se: 0,
                },
                p.bg_toolbar,
            );

            let logo_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 14.0, rect.center().y - 9.0),
                Vec2::splat(18.0),
            );
            draw_logo(ui.painter(), logo_rect, &p);

            let right_rect = Rect::from_min_max(
                Pos2::new(rect.right() - 88.0, rect.top()),
                Pos2::new(rect.right() - 12.0, rect.bottom()),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    if DownloadManagerApp::macos_traffic_button(ui, true).clicked() {
                        vp_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        let mut sh = shared.lock().unwrap();
                        sh.cmds.push(PopupCmd::Close(dl_id));
                        if let Some(ref mc) = sh.main_ctx {
                            mc.request_repaint();
                        }
                    }
                    if DownloadManagerApp::macos_traffic_button(ui, false).clicked() {
                        vp_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    let (mini_r, mini_resp) =
                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                    let m_hov = anim_hover(vp_ctx, mini_resp.id, mini_resp.hovered());
                    ui.painter().circle_filled(
                        mini_r.center(),
                        6.0,
                        lerp_color(p.accent_soft, p.accent_primary, m_hov * 0.7),
                    );
                    ui.painter().rect_filled(
                        Rect::from_center_size(
                            Pos2::new(mini_r.center().x + 1.5, mini_r.center().y + 1.5),
                            Vec2::new(5.0, 3.5),
                        ),
                        CornerRadius::same(1),
                        p.text_primary,
                    );
                    if mini_resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Mini Floating Bar (Always on Top)")
                        .clicked()
                    {
                        shared.lock().unwrap().mini_mode.insert(dl_id);
                    }
                });
            });

            let status_hdr = match item.status {
                DownloadStatus::Completed => "Download Finished",
                DownloadStatus::Downloading => "Downloading",
                DownloadStatus::Paused => "Paused",
                DownloadStatus::Queued => "Queued",
                DownloadStatus::Error => "Download Error",
            };
            ui.painter().text(
                Pos2::new(logo_rect.right() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                status_hdr,
                FontId::proportional(12.5),
                p.text_primary,
            );

            let tabs_w = 152.0_f32;
            let tabs_rect =
                Rect::from_center_size(rect.center(), Vec2::new(tabs_w, rect.height() - 10.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(tabs_rect), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if DownloadManagerApp::small_inline_button(ui, "Download", !is_opt_tab, &p)
                        .clicked()
                    {
                        shared.lock().unwrap().options_tab.remove(&dl_id);
                    }
                    if DownloadManagerApp::small_inline_button(ui, "Options", is_opt_tab, &p)
                        .clicked()
                    {
                        shared.lock().unwrap().options_tab.insert(dl_id);
                    }
                });
            });

            let left_drag = Rect::from_min_max(
                Pos2::new(rect.left(), rect.top()),
                Pos2::new(tabs_rect.left() - 4.0, rect.bottom()),
            );
            let right_drag = Rect::from_min_max(
                Pos2::new(tabs_rect.right() + 4.0, rect.top()),
                Pos2::new(right_rect.left() - 4.0, rect.bottom()),
            );
            for (d_idx, d_rect) in [left_drag, right_drag].into_iter().enumerate() {
                if d_rect.width() > 4.0 {
                    let drag = ui.interact(
                        d_rect,
                        ui.id().with(("vp_drag", dl_id, d_idx)),
                        Sense::click_and_drag(),
                    );
                    if drag.hovered() && vp_ctx.input(|i| i.pointer.primary_pressed()) {
                        vp_ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }
            }
        });

    let target_frac = item.progress_fraction();
    let frac = vp_ctx.animate_value_with_time(
        egui::Id::new(("dl_vp_prog", dl_id)),
        target_frac,
        0.14,
    );
    let bar_col = match item.status {
        DownloadStatus::Downloading => p.accent_primary,
        DownloadStatus::Paused | DownloadStatus::Queued => p.status_warn,
        DownloadStatus::Completed => p.status_ok,
        DownloadStatus::Error => p.status_err,
    };

    // Absolute bottom edge progress bar line (inset inside 14px rounded corners)
    if !is_opt_tab {
        egui::TopBottomPanel::bottom(format!("popup_prog_bottom_{dl_id}"))
            .exact_height(8.0)
            .frame(
                Frame::NONE
                    .fill(p.bg_window)
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: WINDOW_CORNER_RADIUS,
                        se: WINDOW_CORNER_RADIUS,
                    }),
            )
            .show(vp_ctx, |ui| {
                let r = ui.max_rect().shrink2(Vec2::new(14.0, 2.0));
                draw_animated_progress_bar(
                    ui,
                    r,
                    frac,
                    item.status == DownloadStatus::Downloading && !is_dragging_vp,
                    bar_col,
                    &p,
                );
            });
    }

    let central_corners = if is_opt_tab {
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: WINDOW_CORNER_RADIUS,
            se: WINDOW_CORNER_RADIUS,
        }
    } else {
        CornerRadius::ZERO
    };

    egui::CentralPanel::default()
        .frame(
            Frame::NONE
                .fill(p.bg_window)
                .corner_radius(central_corners)
                .inner_margin(Margin::same(10)),
        )
        .show(vp_ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            Frame::NONE
                .fill(p.bg_surface)
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 7.0;

                    if is_opt_tab {
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            if draw_material_checkbox(ui, &mut sl_en, "Speed Limit", &p) {
                                if sl_en && sl_val == 0 {
                                    sl_val = 10;
                                }
                                changed = true;
                            }
                            if ui
                                .add_enabled(
                                    sl_en,
                                    egui::Slider::new(&mut sl_val, 1..=200).show_value(true),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if DownloadManagerApp::small_inline_button(ui, "MB/s", !sl_mbps, &p)
                                .clicked()
                            {
                                sl_mbps = false;
                                changed = true;
                            }
                            if DownloadManagerApp::small_inline_button(ui, "Mbps", sl_mbps, &p)
                                .clicked()
                            {
                                sl_mbps = true;
                                changed = true;
                            }
                        });
                        ui.label(
                            egui::RichText::new(if !sl_en || sl_val == 0 {
                                "Speed limit: Unlimited"
                            } else {
                                "Speed limit enabled (applies on start/resume)"
                            })
                            .font(FontId::proportional(10.5))
                            .color(p.text_muted),
                        );
                        if draw_material_checkbox(
                            ui,
                            &mut shutdown_fin,
                            "Turn off Windows automatically when download is finished",
                            &p,
                        ) {
                            changed = true;
                        }
                        if changed {
                            let mut sh = shared.lock().unwrap();
                            sh.speed_limit_enabled = sl_en;
                            sh.speed_limit_value = sl_val;
                            sh.speed_limit_mbps = sl_mbps;
                            sh.shutdown_on_finish = shutdown_fin;
                            sh.settings_dirty = true;
                        }
                    } else {
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                            ui.painter()
                                .rect_filled(icon_rect, CornerRadius::same(9), p.accent_soft);
                            draw_category_icon(
                                ui.painter(),
                                icon_rect.center(),
                                item.category,
                                p.accent_primary,
                            );
                            ui.add_space(6.0);

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                let name = item.filename.as_deref().unwrap_or(&item.title);
                                let (title_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 18.0),
                                    Sense::hover(),
                                );
                                let galley = ui.painter().layout_no_wrap(
                                    name.to_owned(),
                                    FontId::proportional(13.0),
                                    p.text_primary,
                                );
                                let clip_painter = ui.painter().with_clip_rect(title_rect);
                                if galley.size().x > title_rect.width() && !is_dragging_vp {
                                    let overflow = galley.size().x - title_rect.width() + 24.0;
                                    let t = ui.input(|i| i.time) as f32;
                                    let phase = (t * 0.45).sin() * 0.5 + 0.5;
                                    let x_pos = title_rect.left() - overflow * phase;
                                    clip_painter.galley(
                                        Pos2::new(x_pos, title_rect.top() + 1.0),
                                        galley,
                                        p.text_primary,
                                    );
                                } else {
                                    clip_painter.galley(
                                        Pos2::new(title_rect.left(), title_rect.top() + 1.0),
                                        galley,
                                        p.text_primary,
                                    );
                                }

                                // Minimal link pill right under filename
                                let min_url = item
                                    .url
                                    .trim_start_matches("https://")
                                    .trim_start_matches("http://")
                                    .trim_start_matches("www.");
                                let short_url = if min_url.len() > 54 {
                                    format!("{}...", &min_url[..51])
                                } else {
                                    min_url.to_owned()
                                };
                                let url_bg = if p.mode == crate::theme::ThemeMode::Dark {
                                    Color32::from_rgb(10, 11, 15)
                                } else {
                                    Color32::from_rgb(228, 234, 244)
                                };
                                let url_font = FontId::proportional(10.5);
                                let url_galley = ui.painter().layout_no_wrap(
                                    short_url,
                                    url_font,
                                    p.text_muted,
                                );
                                let pill_w =
                                    (url_galley.size().x + 14.0).min(ui.available_width());
                                let (url_box, _) = ui.allocate_exact_size(
                                    Vec2::new(pill_w, 18.0),
                                    Sense::hover(),
                                );
                                ui.painter()
                                    .rect_filled(url_box, CornerRadius::same(7), url_bg);
                                let url_inner = url_box.shrink2(Vec2::new(7.0, 1.0));
                                ui.painter().with_clip_rect(url_inner).galley(
                                    Pos2::new(
                                        url_inner.left(),
                                        url_inner.center().y - url_galley.size().y * 0.5,
                                    ),
                                    url_galley,
                                    p.text_muted,
                                );
                            });
                        });

                        // Center stats row: left = downloaded / total (%), right = speed • elapsed
                        let pct = (frac * 100.0).clamp(0.0, 100.0);
                        let size_line = if item.total_bytes > 0 {
                            format!(
                                "{} / {}  ({pct:.1}%)",
                                format_bytes(item.downloaded_bytes),
                                format_bytes(item.total_bytes)
                            )
                        } else {
                            format!("{} downloaded", format_bytes(item.downloaded_bytes))
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(size_line)
                                    .font(FontId::proportional(12.0))
                                    .color(p.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let time_str = if item.status == DownloadStatus::Downloading
                                        && item.total_bytes > item.downloaded_bytes
                                        && item.speed_bps > 512.0
                                    {
                                        let rem = (item.total_bytes - item.downloaded_bytes) as f64
                                            / item.speed_bps;
                                        format!("{} left", format_duration(rem))
                                    } else {
                                        format_duration(item.current_elapsed_secs())
                                    };
                                    let speed_time = format!(
                                        "{}  •  {time_str}",
                                        format_speed(item.speed_bps),
                                    );
                                    ui.label(
                                        egui::RichText::new(speed_time)
                                            .font(FontId::proportional(11.5))
                                            .color(p.accent_primary),
                                    );
                                },
                            );
                        });
                    }
                });

            ui.horizontal(|ui| {
                if DownloadManagerApp::fixed_inline_button(ui, "Hide Window", 104.0, false, &p)
                    .clicked()
                {
                    vp_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    let mut sh = shared.lock().unwrap();
                    sh.cmds.push(PopupCmd::Close(dl_id));
                    if let Some(ref mc) = sh.main_ctx {
                        mc.request_repaint();
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if item.status == DownloadStatus::Downloading {
                        if DownloadManagerApp::fixed_inline_button(
                            ui,
                            "Stop Download",
                            116.0,
                            false,
                            &p,
                        )
                        .clicked()
                        {
                            let mut sh = shared.lock().unwrap();
                            if let Some(ref tx) = sh.bg_tx {
                                let _ = tx.send(PopupCmd::Stop(dl_id));
                            } else {
                                sh.cmds.push(PopupCmd::Stop(dl_id));
                            }
                            if let Some(ref mc) = sh.main_ctx {
                                mc.request_repaint();
                            }
                            vp_ctx.request_repaint_after(Duration::from_millis(16));
                        }
                    } else if item.status == DownloadStatus::Completed {
                        if DownloadManagerApp::fixed_inline_button(
                            ui,
                            "Open Folder",
                            108.0,
                            true,
                            &p,
                        )
                        .clicked()
                        {
                            let mut sh = shared.lock().unwrap();
                            sh.cmds.push(PopupCmd::OpenFolder(
                                item.output_dir.clone(),
                                item.filename.clone(),
                            ));
                            if let Some(ref mc) = sh.main_ctx {
                                mc.request_repaint();
                            }
                        }
                    } else if DownloadManagerApp::fixed_inline_button(ui, "Resume", 92.0, true, &p)
                        .clicked()
                    {
                        let mut sh = shared.lock().unwrap();
                        if let Some(ref tx) = sh.bg_tx {
                            let _ = tx.send(PopupCmd::Resume(dl_id));
                        } else {
                            sh.cmds.push(PopupCmd::Resume(dl_id));
                        }
                        if let Some(ref mc) = sh.main_ctx {
                            mc.request_repaint();
                        }
                        vp_ctx.request_repaint_after(Duration::from_millis(16));
                    }
                });
            });
        });
}

#[cfg(windows)]
fn apply_win11_rounded_corners_for_title(title: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn GetActiveWindow() -> isize;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const u32, size: u32) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd == 0 {
            hwnd = GetActiveWindow();
        }
        if hwnd != 0 {
            let pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const u32,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

impl DownloadManagerApp {
    fn sync_tray_theme(&self) {
        let p = self.palette();
        self.tray.update_theme(TrayTheme {
            bg_elevated: (p.bg_elevated.r(), p.bg_elevated.g(), p.bg_elevated.b()),
            bg_hover: (p.bg_hover.r(), p.bg_hover.g(), p.bg_hover.b()),
            border: (
                p.border_highlight.r(),
                p.border_highlight.g(),
                p.border_highlight.b(),
            ),
            text_primary: (p.text_primary.r(), p.text_primary.g(), p.text_primary.b()),
            accent: (
                p.accent_primary.r(),
                p.accent_primary.g(),
                p.accent_primary.b(),
            ),
            danger: (p.status_err.r(), p.status_err.g(), p.status_err.b()),
            queue_running: self.queue_running,
        });
    }
}

impl eframe::App for DownloadManagerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.tray.destroy();
        let mut dls = std::mem::take(&mut self.store.user_data.downloads);
        self.dm_stop_all(&mut dls);
        self.store.user_data.downloads = dls;
        self.store.flush_now();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        {
            let mut dm = self.download_manager.lock().unwrap();
            dm.set_repaint_ctx(ctx.clone());
            dm.rate_limit_bps = self.store.settings.speed_limit_bytes_per_sec();
        }
        self.tray.capture_main_hwnd_if_unset();
        self.sync_tray_theme();

        if ctx.input(|i| i.viewport().close_requested())
            && !self.really_exit.load(Ordering::SeqCst)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.minimize_to_tray(ctx);
        }

        while let Ok(ev) = self.tray.rx.try_recv() {
            match ev {
                TrayEvent::ShowMain => self.restore_from_tray(ctx),
                TrayEvent::NewDownload => {
                    self.restore_from_tray(ctx);
                    self.open_new_download_modal();
                }
                TrayEvent::ToggleQueue => {
                    self.queue_running = !self.queue_running;
                    if self.queue_running {
                        self.tick_queue_scheduler();
                        self.store.record_action("[QUEUE] Started");
                    } else {
                        self.store.record_action("[QUEUE] Stopped");
                    }
                }
                TrayEvent::OpenSettings => {
                    self.restore_from_tray(ctx);
                    self.active_view = ActiveView::Settings;
                }
                TrayEvent::Exit => {
                    self.really_exit.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.logo_texture.is_none() {
            let rgba = include_bytes!("../assets/icon64.rgba");
            let img = egui::ColorImage::from_rgba_unmultiplied([64, 64], rgba);
            self.logo_texture = Some(ctx.load_texture(
                "sdm_app_logo",
                img,
                egui::TextureOptions::LINEAR,
            ));
        }

        while let Ok(cap) = self.bridge_rx.try_recv() {
            self.open_captured_download(cap, ctx);
        }

        // Sync background-polled popup items back into store.user_data.downloads
        let mut completed_names = Vec::new();
        let mut dl_changed = false;
        if let Ok(mut sh) = self.popup_shared.lock() {
            sh.segments = self.store.settings.segments_per_download;
            for (id, snap) in &sh.items {
                if let Some(dst) = self.store.user_data.downloads.iter_mut().find(|d| d.id == *id) {
                    if dst.status != snap.status || dst.filename != snap.filename {
                        dl_changed = true;
                    }
                    *dst = snap.clone();
                }
            }
            completed_names.append(&mut sh.pending_completed);
        }
        let (poll_changed, poll_completed) = self
            .download_manager
            .lock()
            .unwrap()
            .poll(&mut self.store.user_data.downloads);
        dl_changed |= poll_changed;
        completed_names.extend(poll_completed);
        if dl_changed {
            self.store.mark_dirty();
        }
        self.tick_queue_scheduler();

        // Monotonic progress tracking (visual smoothing runs at 100Hz in popup/UI)
        for item in &mut self.store.user_data.downloads {
            if item.status == DownloadStatus::Downloading {
                let raw = item.raw_progress_fraction();
                if raw > item.smooth_progress {
                    item.smooth_progress = raw;
                }
            }
        }

        let any_completed = !completed_names.is_empty();
        for name in completed_names {
            self.store
                .record_action(format!("[FINISHED] Download Finished: {name}"));
            let dir_and_file = self
                .store
                .user_data
                .downloads
                .iter()
                .find(|d| d.filename.as_deref() == Some(name.as_str()) || d.title == name)
                .map(|d| (d.output_dir.clone(), d.filename.clone()))
                .unwrap_or_else(|| (self.store.settings.download_dir.clone(), None));
            self.notification_banner = Some((
                name.clone(),
                dir_and_file.0,
                dir_and_file.1,
                Instant::now(),
            ));
            send_windows_notification("Download Finished".to_owned(), name);
        }
        if any_completed
            && self.store.settings.shutdown_on_finish
            && !self.dm_has_active()
        {
            self.store
                .record_action("[SYSTEM] Auto-shutdown triggered after downloads finished");
            self.store.flush_now();
            crate::downloader::trigger_windows_shutdown();
        }
        if let Some((_, _, _, since)) = &self.notification_banner {
            if since.elapsed() > Duration::from_secs(12) {
                self.notification_banner = None;
            }
        }
        self.store.poll();

        if let Some(until) = self.main_topmost_until {
            if Instant::now() >= until {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    egui::WindowLevel::Normal,
                ));
                self.main_topmost_until = None;
            }
        }

        if ctx.input(|i| i.viewport().minimized) == Some(true) {
            self.render_download_popups(ctx);
            if self.dm_has_active() {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            return;
        }

        if self.dm_has_active()
            || self.store.sync_state == SyncState::Pending
            || self.store.sync_state == SyncState::Saving
            || self.analyze_rx.is_some()
            || self.update_check_rx.is_some()
            || self.update_apply_rx.is_some()
            || self.main_topmost_until.is_some()
            || !self.popup_topmost_until.is_empty()
        {
            let main_focused = ctx.input(|i| i.viewport().focused) == Some(true);
            ctx.request_repaint_after(Duration::from_millis(if main_focused { 16 } else { 50 }));
            if main_focused {
                for &dl_id in &self.open_download_windows {
                    ctx.request_repaint_of(egui::ViewportId::from_hash_of(("dl_popup_win", dl_id)));
                }
            }
        }

        self.handle_keyboard_shortcuts(ctx);
        self.render_title_bar(ctx);

        let p = self.palette();
        let bottom_corners = CornerRadius {
            nw: 0,
            ne: 0,
            sw: WINDOW_CORNER_RADIUS,
            se: WINDOW_CORNER_RADIUS,
        };

        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::same(12)))
            .show(ctx, |ui| {
                let panel_rect = ctx.screen_rect().with_min_y(TITLE_BAR_HEIGHT);
                ui.painter()
                    .rect_filled(panel_rect, bottom_corners, p.bg_window);

                self.render_action_buttons(ui);
                ui.add_space(10.0);

                if let Some((finished_name, out_dir, fname, _)) = self.notification_banner.clone() {
                    let banner_t =
                        anim_expand(ctx, ui.id().with("finish_banner_anim"), true);
                    Frame::NONE
                        .fill(p.bg_elevated)
                        .stroke(Stroke::new(1.0_f32, p.border_highlight))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_height(28.0 * banner_t);
                            ui.horizontal(|ui| {
                                let (dot_r, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                ui.painter().circle_filled(dot_r.center(), 4.5, p.status_ok);
                                ui.label(
                                    egui::RichText::new("Download Finished:")
                                        .font(FontId::proportional(12.5))
                                        .strong()
                                        .color(p.status_ok),
                                );
                                ui.add_sized(
                                    Vec2::new((ui.available_width() - 210.0).max(120.0), 20.0),
                                    egui::Label::new(
                                        egui::RichText::new(&finished_name)
                                            .font(FontId::proportional(12.5))
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if Self::small_inline_button(ui, "Dismiss", false, &p)
                                            .clicked()
                                        {
                                            self.notification_banner = None;
                                        }
                                        if Self::small_inline_button(ui, "Open Folder", true, &p)
                                            .clicked()
                                        {
                                            open_download_folder(&out_dir, fname.as_deref());
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }

                match self.active_view {
                    ActiveView::Downloads => self.render_downloads_view(ui),
                    ActiveView::Settings => match render_settings_page(
                        ui,
                        &mut self.store,
                        &mut self.settings_state,
                        &p,
                    ) {
                        SettingsAction::None => {}
                        SettingsAction::BackToDownloads => {
                            self.active_view = ActiveView::Downloads;
                        }
                        SettingsAction::OpenBrowserExtensions => {
                            self.active_view = ActiveView::BrowserExtensions;
                        }
                        SettingsAction::ClearDownloadList => {
                            self.queue_running = false;
                            self.download_manager.lock().unwrap().stop_all(&mut self.store.user_data.downloads);
                            self.store.user_data.downloads.clear();
                            self.open_download_windows.clear();
                            self.selected_download_id = None;
                            self.store.record_action("[CLEAR] Download list cleared");
                            self.store.mark_dirty();
                        }
                    },
                    ActiveView::BrowserExtensions => {
                        if let BrowserViewAction::BackToDownloads = render_browser_extensions_page(
                            ui,
                            &mut self.store,
                            &mut self.browser_state,
                            &p,
                        ) {
                            self.active_view = ActiveView::Downloads;
                        }
                    }
                }
            });

        self.render_dropdown_menu(ctx);
        self.render_search_popover(ctx);
        self.render_new_download_modal(ctx);
        self.render_properties_modal(ctx);
        self.render_delete_confirm_modal(ctx);
        self.render_help_modal(ctx);
        self.render_internet_permission_modal(ctx);
        self.render_download_popups(ctx);

        // Mild bluish-tinted edge stroke across the entire window (including title bar)
        let mild_edge = Color32::from_rgba_unmultiplied(
            p.accent_primary.r(),
            p.accent_primary.g(),
            p.accent_primary.b(),
            if p.mode == crate::theme::ThemeMode::Dark {
                48
            } else {
                64
            },
        );
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("main_window_border"),
        ))
        .rect_stroke(
            ctx.screen_rect(),
            CornerRadius::same(WINDOW_CORNER_RADIUS),
            Stroke::new(1.0_f32, mild_edge),
            StrokeKind::Inside,
        );
    }
}
