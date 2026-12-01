use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};

use crate::icons::Category;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Downloading,
    Paused,
    Queued,
    Completed,
    Error,
}

impl DownloadStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Downloading => "DOWNLOADING",
            Self::Paused => "PAUSED",
            Self::Queued => "QUEUED",
            Self::Completed => "COMPLETED",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub output_dir: String,
    #[serde(default)]
    pub temp_dir: String,
    #[serde(default)]
    pub format_spec: Option<String>,
    #[serde(default)]
    pub custom_filename: Option<String>,
    pub filename: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: f64,
    pub status: DownloadStatus,
    pub error_message: Option<String>,
    pub category: Category,
    #[serde(default)]
    pub elapsed_secs: f64,
    #[serde(skip)]
    pub smooth_progress: f32,
    #[serde(skip)]
    pub active_started_at: Option<Instant>,
}

#[derive(Clone, Deserialize)]
pub struct FormatOption {
    pub label: String,
    pub format_spec: String,
}

pub struct AnalyzeResult {
    pub title: String,
    pub formats: Vec<FormatOption>,
}

impl DownloadItem {
    pub fn raw_progress_fraction(&self) -> f32 {
        if self.status == DownloadStatus::Completed {
            return 1.0;
        }
        if self.total_bytes == 0 {
            return 0.0;
        }
        (self.downloaded_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
    }

    pub fn progress_fraction(&self) -> f32 {
        let raw = self.raw_progress_fraction();
        match self.status {
            DownloadStatus::Completed => 1.0,
            _ => self.smooth_progress.max(raw).clamp(0.0, 1.0),
        }
    }

    pub fn current_elapsed_secs(&self) -> f64 {
        let active = self
            .active_started_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        self.elapsed_secs + active
    }

    fn flush_active_elapsed(&mut self) {
        if let Some(started) = self.active_started_at.take() {
            self.elapsed_secs += started.elapsed().as_secs_f64();
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WorkerEvent {
    Info {
        title: String,
        total_bytes: u64,
    },
    Progress {
        title: String,
        filename: Option<String>,
        downloaded_bytes: u64,
        total_bytes: u64,
        speed: f64,
    },
    Finished {
        title: String,
        filename: Option<String>,
        total_bytes: u64,
    },
    Formats {
        title: String,
        formats: Vec<FormatOption>,
    },
    Error {
        message: String,
    },
}

enum InternalEvent {
    Worker(WorkerEvent),
    Exited,
}

struct ActiveWorker {
    child: Child,
    rx: Receiver<InternalEvent>,
}

#[derive(Default)]
pub struct DownloadManager {
    workers: HashMap<u64, ActiveWorker>,
    pub rate_limit_bps: u64,
    repaint_ctx: Option<eframe::egui::Context>,
}

impl DownloadManager {
    pub fn set_repaint_ctx(&mut self, ctx: eframe::egui::Context) {
        if self.repaint_ctx.is_none() {
            self.repaint_ctx = Some(ctx);
        }
    }

    pub fn active_count(&self) -> usize {
        self.workers.len()
    }

    pub fn start(&mut self, item: &mut DownloadItem, segments: u32) {
        if self.workers.contains_key(&item.id) {
            return;
        }

        let script_path = locate_downloader_script();
        let mut cmd = Command::new(locate_python_exe());
        cmd.arg(&script_path)
            .arg("--url")
            .arg(&item.url)
            .arg("--out-dir")
            .arg(&item.output_dir)
            .arg("--segments")
            .arg(segments.clamp(1, 32).to_string());
        if !item.temp_dir.trim().is_empty() {
            cmd.arg("--temp-dir").arg(&item.temp_dir);
        }
        if self.rate_limit_bps > 0 {
            cmd.arg("--rate-limit").arg(self.rate_limit_bps.to_string());
        }
        if let Some(ref fmt) = item.format_spec {
            if !fmt.trim().is_empty() {
                cmd.arg("--format").arg(fmt);
            }
        }
        if let Some(ref fname) = item.custom_filename {
            if !fname.trim().is_empty() {
                cmd.arg("--filename").arg(fname.trim());
            }
        }
        cmd.env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        match cmd.spawn() {
            Ok(mut child) => {
                let (tx, rx) = mpsc::channel::<InternalEvent>();
                if let Some(stdout) = child.stdout.take() {
                    let repaint = self.repaint_ctx.clone();
                    thread::spawn(move || {
                        let reader = BufReader::new(stdout);
                        for line in reader.lines().map_while(Result::ok) {
                            let trimmed = line.trim();
                            let Some(json_start) = trimmed.find('{') else {
                                continue;
                            };
                            if let Ok(ev) = serde_json::from_str::<WorkerEvent>(&trimmed[json_start..]) {
                                if tx.send(InternalEvent::Worker(ev)).is_err() {
                                    break;
                                }
                                if let Some(ref c) = repaint {
                                    c.request_repaint();
                                }
                            }
                        }
                        let _ = tx.send(InternalEvent::Exited);
                        if let Some(ref c) = repaint {
                            c.request_repaint();
                        }
                    });
                }

                item.status = DownloadStatus::Downloading;
                item.error_message = None;
                item.smooth_progress = item.raw_progress_fraction();
                item.active_started_at = Some(Instant::now());
                self.workers.insert(item.id, ActiveWorker { child, rx });
            }
            Err(err) => {
                item.status = DownloadStatus::Error;
                item.error_message = Some(format!("Failed to launch python: {err}"));
            }
        }
    }

    pub fn stop(&mut self, item: &mut DownloadItem) {
        if let Some(mut worker) = self.workers.remove(&item.id) {
            let pid = worker.child.id();
            let _ = worker.child.kill();
            thread::spawn(move || {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let _ = Command::new("taskkill")
                        .args(["/PID", &pid.to_string(), "/T", "/F"])
                        .creation_flags(0x0800_0000)
                        .output();
                }
                let _ = worker.child.wait();
            });
        }
        item.flush_active_elapsed();
        if item.status == DownloadStatus::Downloading {
            item.status = DownloadStatus::Paused;
            item.speed_bps = 0.0;
        }
    }

    pub fn stop_all(&mut self, items: &mut [DownloadItem]) {
        for item in items {
            if item.status == DownloadStatus::Downloading {
                self.stop(item);
            }
        }
    }

    pub fn has_active(&self) -> bool {
        !self.workers.is_empty()
    }

    /// Returns (status_changed, completed_names).
    pub fn poll(&mut self, items: &mut [DownloadItem]) -> (bool, Vec<String>) {
        self.poll_iter(items.iter_mut())
    }

    pub fn poll_iter<'a, I>(&mut self, items: I) -> (bool, Vec<String>)
    where
        I: IntoIterator<Item = &'a mut DownloadItem>,
    {
        let mut status_changed = false;
        let mut completed_names = Vec::new();
        let mut finished_ids = Vec::new();

        for item in items {
            let Some(worker) = self.workers.get(&item.id) else {
                continue;
            };

            while let Ok(ev) = worker.rx.try_recv() {
                match ev {
                    InternalEvent::Worker(WorkerEvent::Info { title, total_bytes }) => {
                        if !title.is_empty() {
                            item.title = title;
                        }
                        if total_bytes > 0 && item.total_bytes == 0 {
                            item.total_bytes = total_bytes;
                        }
                        status_changed = true;
                    }
                    InternalEvent::Worker(WorkerEvent::Progress {
                        title,
                        filename,
                        downloaded_bytes,
                        total_bytes,
                        speed,
                    }) => {
                        if !title.is_empty() && item.title != title {
                            item.title = title;
                        }
                        if let Some(ref fname) = filename {
                            if item.category == Category::Main || item.category == Category::All {
                                item.category = if item.format_spec.as_deref() == Some("ba/b") {
                                    Category::Musics
                                } else {
                                    detect_category(&item.url, Some(fname))
                                };
                            }
                            if item.filename.as_deref() != Some(fname.as_str()) {
                                item.filename = filename;
                                status_changed = true;
                            }
                        }
                        item.downloaded_bytes = item.downloaded_bytes.max(downloaded_bytes);
                        if total_bytes > 0 {
                            item.total_bytes = item.total_bytes.max(total_bytes);
                        }
                        item.speed_bps = speed;
                        let raw = item.raw_progress_fraction();
                        item.smooth_progress = item.smooth_progress.max(raw);
                    }
                    InternalEvent::Worker(WorkerEvent::Finished {
                        title,
                        filename,
                        total_bytes,
                    }) => {
                        status_changed = true;
                        if !title.is_empty() {
                            item.title = title;
                        }
                        if let Some(ref fname) = filename {
                            if item.category == Category::Main || item.category == Category::All {
                                item.category = if item.format_spec.as_deref() == Some("ba/b") {
                                    Category::Musics
                                } else {
                                    detect_category(&item.url, Some(fname))
                                };
                            }
                            item.filename = filename;
                        }
                        if total_bytes > 0 {
                            item.total_bytes = total_bytes;
                            item.downloaded_bytes = total_bytes;
                        }
                        item.flush_active_elapsed();
                        item.smooth_progress = 1.0;
                        item.speed_bps = 0.0;
                        item.status = DownloadStatus::Completed;
                        let name = item.filename.clone().unwrap_or_else(|| item.title.clone());
                        completed_names.push(name);
                        finished_ids.push(item.id);
                    }
                    InternalEvent::Worker(WorkerEvent::Formats { .. }) => {}
                    InternalEvent::Worker(WorkerEvent::Error { message }) => {
                        status_changed = true;
                        item.flush_active_elapsed();
                        item.status = DownloadStatus::Error;
                        item.speed_bps = 0.0;
                        item.error_message = Some(message);
                        finished_ids.push(item.id);
                    }
                    InternalEvent::Exited => {
                        item.flush_active_elapsed();
                        if item.status == DownloadStatus::Downloading {
                            status_changed = true;
                            if item.total_bytes > 0 && item.downloaded_bytes >= item.total_bytes {
                                item.status = DownloadStatus::Completed;
                                item.smooth_progress = 1.0;
                            } else {
                                item.status = DownloadStatus::Error;
                                item.error_message =
                                    Some("Download worker exited unexpectedly".to_owned());
                            }
                            item.speed_bps = 0.0;
                        }
                        finished_ids.push(item.id);
                    }
                }
            }
        }

        for id in finished_ids {
            if let Some(mut worker) = self.workers.remove(&id) {
                let _ = worker.child.wait();
            }
        }

        (status_changed, completed_names)
    }
}

pub fn analyze_url_async(url: String) -> Receiver<Result<AnalyzeResult, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let script_path = locate_downloader_script();
        let mut cmd = Command::new(locate_python_exe());
        cmd.arg(&script_path)
            .arg("--analyze")
            .arg("--url")
            .arg(&url)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        match cmd.output() {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                for line in stdout.lines() {
                    let trimmed = line.trim();
                    let Some(idx) = trimmed.find('{') else {
                        continue;
                    };
                    if let Ok(ev) = serde_json::from_str::<WorkerEvent>(&trimmed[idx..]) {
                        match ev {
                            WorkerEvent::Formats { title, formats } => {
                                let _ = tx.send(Ok(AnalyzeResult { title, formats }));
                                return;
                            }
                            WorkerEvent::Error { message } => {
                                let _ = tx.send(Err(message));
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                let _ = tx.send(Err("Could not parse format information".to_owned()));
            }
            Err(err) => {
                let _ = tx.send(Err(format!("Failed to run python analyzer: {err}")));
            }
        }
    });
    rx
}

pub fn open_download_folder(output_dir: &str, filename: Option<&str>) {
    #[cfg(windows)]
    {
        let clean_dir = output_dir.trim().replace('/', "\\");
        let dir_path = PathBuf::from(&clean_dir);
        let target_dir = if dir_path.exists() {
            dir_path
        } else {
            let _ = std::fs::create_dir_all(&dir_path);
            dir_path
        };

        if let Some(fname) = filename {
            let full_path = target_dir.join(fname);
            if full_path.exists() {
                let full_str = full_path
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .to_owned();
                let _ = Command::new("explorer.exe")
                    .raw_arg(format!("/select,\"{full_str}\""))
                    .spawn();
                return;
            }
        }
        let dir_str = target_dir
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let _ = Command::new("explorer.exe").arg(&dir_str).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = (output_dir, filename);
    }
}

pub fn send_windows_notification(title: String, message: String) {
    #[cfg(windows)]
    thread::spawn(move || {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let safe_title = title.replace('\'', "''");
        let safe_msg = message.replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $n = New-Object System.Windows.Forms.NotifyIcon; \
             $n.Icon = [System.Drawing.SystemIcons]::Information; \
             $n.BalloonTipTitle = '{safe_title}'; \
             $n.BalloonTipText = '{safe_msg}'; \
             $n.Visible = $true; \
             $n.ShowBalloonTip(5000); \
             Start-Sleep -Seconds 5; \
             $n.Dispose()"
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    });
}

pub fn locate_python_exe() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("runtime").join("python").join("python.exe");
            if bundled.exists() {
                return bundled;
            }
        }
    }
    let local_bundled = PathBuf::from("runtime").join("python").join("python.exe");
    if local_bundled.exists() {
        return local_bundled;
    }
    PathBuf::from("python")
}

fn locate_downloader_script() -> PathBuf {
    let local = PathBuf::from("scripts").join("downloader.py");
    if local.exists() {
        return local;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside_exe = dir.join("scripts").join("downloader.py");
            if beside_exe.exists() {
                return beside_exe;
            }
        }
    }
    local
}

pub fn detect_category(url: &str, filename: Option<&str>) -> Category {
    let raw_target = filename.unwrap_or(url).to_ascii_lowercase();
    let target = raw_target
        .split('?')
        .next()
        .unwrap_or(&raw_target)
        .split('#')
        .next()
        .unwrap_or(&raw_target);
    let ext = target.rsplit('.').next().unwrap_or("");
    let by_ext = match ext {
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" => Some(Category::Videos),
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" => Some(Category::Musics),
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" => Some(Category::Compressed),
        "exe" | "msi" | "dmg" | "deb" | "rpm" | "appimage" | "apk" | "iso" => {
            Some(Category::Programs)
        }
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => Some(Category::Pictures),
        "pdf" | "doc" | "docx" | "txt" | "md" | "xlsx" | "pptx" | "csv" | "json" => {
            Some(Category::Document)
        }
        _ => None,
    };
    if let Some(cat) = by_ext {
        return cat;
    }

    let u = url.to_ascii_lowercase();
    if u.contains("youtube.com")
        || u.contains("youtu.be")
        || u.contains("vimeo.com")
        || u.contains("facebook.com")
        || u.contains("fb.watch")
        || u.contains("instagram.com")
        || u.contains("instagr.am")
        || u.contains("tiktok.com")
    {
        return Category::Videos;
    }

    Category::All
}

pub fn delete_downloaded_file(item: &DownloadItem) -> Result<(), String> {
    let mut candidates: Vec<String> = Vec::new();
    for raw in [
        item.filename.as_deref(),
        item.custom_filename.as_deref(),
        Some(item.title.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            candidates.push(trimmed.to_owned());
            if let Some((stem, _)) = trimmed.rsplit_once('.') {
                if !stem.is_empty() {
                    candidates.push(stem.to_owned());
                }
            }
        }
    }

    let mut dirs_to_clean = Vec::new();
    if !item.output_dir.trim().is_empty() {
        dirs_to_clean.push(PathBuf::from(&item.output_dir));
    }
    if !item.temp_dir.trim().is_empty() {
        let t = PathBuf::from(&item.temp_dir);
        if !dirs_to_clean.contains(&t) {
            dirs_to_clean.push(t);
        }
    }

    for dir in dirs_to_clean {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            let is_part = lower.ends_with(".part")
                || lower.ends_with(".ytdl")
                || lower.ends_with(".tmp")
                || lower.ends_with(".sdm_part");
            let matches_exact = candidates.iter().any(|c| fname == c);
            let matches_part = is_part
                && candidates
                    .iter()
                    .any(|c| fname == format!("{c}.part") || fname.starts_with(&format!("{c}.")));
            if matches_exact || matches_part {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(())
}

pub fn format_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m:02}m {s:02}s")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed(bps: f64) -> String {
    if bps <= 0.0 {
        return "0 KB/s".to_owned();
    }
    format!("{}/s", format_bytes(bps as u64))
}

pub fn trigger_windows_shutdown() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = Command::new("shutdown")
            .args([
                "/s",
                "/t",
                "20",
                "/c",
                "Stable Download Manager: All downloads finished.",
            ])
            .creation_flags(0x0800_0000)
            .output();
        let ok = out.map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            // Fallback with UAC elevation if standard user lacks shutdown privilege
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Start-Process shutdown -ArgumentList '/s /t 20' -Verb RunAs",
                ])
                .creation_flags(0x0800_0000)
                .spawn();
        }
    }
}

pub fn prompt_admin_permission_if_needed() {
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn IsUserAnAdmin() -> i32;
        }
        if unsafe { IsUserAnAdmin() } == 0 {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Start-Process cmd -ArgumentList '/c exit 0' -Verb RunAs -WindowStyle Hidden",
                ])
                .creation_flags(0x0800_0000)
                .spawn();
        }
    }
}
