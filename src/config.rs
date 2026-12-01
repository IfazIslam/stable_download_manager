use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::downloader::{DownloadItem, DownloadStatus};
use crate::icons::Category;
use crate::theme::{AccentPreset, ThemeMode};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BrowserExtensionSettings {
    pub chrome_enabled: bool,
    pub chrome_extension_id: String,
    pub firefox_enabled: bool,
    pub firefox_addon_id: String,
    pub local_bridge_port: u16,
}

impl Default for BrowserExtensionSettings {
    fn default() -> Self {
        Self {
            chrome_enabled: true,
            chrome_extension_id: String::new(),
            firefox_enabled: true,
            firefox_addon_id: "stable-download-manager@local".to_owned(),
            local_bridge_port: 48620,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub cache_dir: String,
    pub user_data_dir: String,
    pub download_dir: String,
    #[serde(default = "default_temp_dir_string")]
    pub temp_dir: String,
    pub local_first_sync: bool,
    pub sync_debounce_ms: u64,
    pub max_cache_mb: u32,
    pub max_concurrent_downloads: u32,
    pub segments_per_download: u32,
    pub auto_categorize: bool,
    pub remember_last_category: bool,
    pub persist_action_history: bool,
    #[serde(default)]
    pub internet_access_granted: Option<bool>,
    #[serde(default)]
    pub theme_mode: ThemeMode,
    #[serde(default)]
    pub accent_preset: AccentPreset,
    #[serde(default = "default_custom_accent")]
    pub custom_accent_rgb: [u8; 3],
    #[serde(default)]
    pub speed_limit_enabled: bool,
    #[serde(default)]
    pub speed_limit_value: u32,
    #[serde(default)]
    pub speed_limit_mbps: bool,
    #[serde(default)]
    pub shutdown_on_finish: bool,
    #[serde(default = "default_true")]
    pub colored_toolbar: bool,
    #[serde(default = "default_github_repo")]
    pub github_repo: String,
    #[serde(default)]
    pub browser_extensions: BrowserExtensionSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        let base = default_base_dir();
        let downloads = default_download_dir();
        Self {
            cache_dir: base.join("cache").to_string_lossy().into_owned(),
            user_data_dir: base.join("userdata").to_string_lossy().into_owned(),
            download_dir: downloads.to_string_lossy().into_owned(),
            temp_dir: base.join("temp").to_string_lossy().into_owned(),
            local_first_sync: true,
            sync_debounce_ms: 350,
            max_cache_mb: 512,
            max_concurrent_downloads: 4,
            segments_per_download: 8,
            auto_categorize: true,
            remember_last_category: true,
            persist_action_history: true,
            internet_access_granted: None,
            theme_mode: ThemeMode::Dark,
            accent_preset: AccentPreset::Blue,
            custom_accent_rgb: default_custom_accent(),
            speed_limit_enabled: false,
            speed_limit_value: 0,
            speed_limit_mbps: false,
            shutdown_on_finish: false,
            colored_toolbar: true,
            github_repo: default_github_repo(),
            browser_extensions: BrowserExtensionSettings::default(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UserData {
    pub selected_category: Category,
    pub action_history: Vec<String>,
    pub total_actions_recorded: u64,
    #[serde(default)]
    pub downloads: Vec<DownloadItem>,
    #[serde(default = "default_next_id")]
    pub next_download_id: u64,
}

fn default_true() -> bool {
    true
}

fn default_custom_accent() -> [u8; 3] {
    [168, 199, 250]
}

impl AppSettings {
    pub fn speed_limit_bytes_per_sec(&self) -> u64 {
        if !self.speed_limit_enabled || self.speed_limit_value == 0 {
            return 0;
        }
        if self.speed_limit_mbps {
            (self.speed_limit_value as u64) * 125_000
        } else {
            (self.speed_limit_value as u64) * 1_048_576
        }
    }
}

fn default_github_repo() -> String {
    "IfazIslam/stable_download_manager".to_owned()
}

fn default_next_id() -> u64 {
    1
}

impl Default for UserData {
    fn default() -> Self {
        Self {
            selected_category: Category::All,
            action_history: vec![
                "[INIT] Stable Download Manager ready".to_owned(),
                "[INFO] Local-first cache & settings store active".to_owned(),
            ],
            total_actions_recorded: 0,
            downloads: Vec::new(),
            next_download_id: 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    Synced,
    Pending,
    Saving,
    Error,
}

enum PersistJob {
    SaveAll {
        bootstrap_path: PathBuf,
        user_data_dir: PathBuf,
        cache_dir: PathBuf,
        settings: AppSettings,
        user_data: UserData,
    },
    ClearCache {
        cache_dir: PathBuf,
    },
    ClearTemp {
        temp_dir: PathBuf,
    },
}

pub enum PersistResult {
    Saved { cache_bytes: u64 },
    CacheCleared,
    TempCleared,
    Error(String),
}

pub struct LocalStore {
    pub settings: AppSettings,
    pub user_data: UserData,
    pub sync_state: SyncState,
    pub last_error: Option<String>,
    pub cache_bytes: u64,
    bootstrap_path: PathBuf,
    dirty_since: Option<Instant>,
    tx: Sender<PersistJob>,
    rx: Receiver<PersistResult>,
}

impl LocalStore {
    pub fn load() -> Self {
        let bootstrap_path = default_base_dir().join("bootstrap.json");

        let mut settings = read_json::<AppSettings>(&bootstrap_path).unwrap_or_default();
        let settings_file = PathBuf::from(&settings.user_data_dir).join("settings.json");
        if let Some(loaded_settings) = read_json::<AppSettings>(&settings_file) {
            settings = loaded_settings;
        }
        if settings.github_repo.trim().is_empty() {
            settings.github_repo = default_github_repo();
        }

        let user_data_file = PathBuf::from(&settings.user_data_dir).join("user_data.json");
        let mut user_data = read_json::<UserData>(&user_data_file).unwrap_or_default();
        if !settings.remember_last_category || user_data.selected_category == Category::Main {
            user_data.selected_category = Category::All;
        }
        for d in &mut user_data.downloads {
            if d.category == Category::Main {
                d.category = Category::All;
            }
        }
        if !settings.persist_action_history {
            user_data.action_history = UserData::default().action_history;
        }
        for item in &mut user_data.downloads {
            if item.status == DownloadStatus::Downloading {
                item.status = DownloadStatus::Paused;
                item.speed_bps = 0.0;
            }
        }

        let cache_bytes = dir_size_bytes(Path::new(&settings.cache_dir))
            + dir_size_bytes(Path::new(&settings.temp_dir))
            + part_files_size_bytes(Path::new(&settings.download_dir));

        let (job_tx, job_rx) = mpsc::channel::<PersistJob>();
        let (res_tx, res_rx) = mpsc::channel::<PersistResult>();

        thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                let res = match job {
                    PersistJob::SaveAll {
                        bootstrap_path,
                        user_data_dir,
                        cache_dir,
                        settings,
                        user_data,
                    } => save_all_atomic(&bootstrap_path, &user_data_dir, &cache_dir, &settings, &user_data),
                    PersistJob::ClearCache { cache_dir } => clear_cache_dir(&cache_dir),
                    PersistJob::ClearTemp { temp_dir } => {
                        clear_dir_contents(&temp_dir, "temp", PersistResult::TempCleared)
                    }
                };
                let _ = res_tx.send(res);
            }
        });

        Self {
            settings,
            user_data,
            sync_state: SyncState::Synced,
            last_error: None,
            cache_bytes,
            bootstrap_path,
            dirty_since: None,
            tx: job_tx,
            rx: res_rx,
        }
    }

    pub fn mark_dirty(&mut self) {
        if self.settings.local_first_sync {
            self.dirty_since = Some(Instant::now());
            self.sync_state = SyncState::Pending;
        }
    }

    pub fn record_action(&mut self, msg: impl Into<String>) {
        self.user_data.action_history.push(msg.into());
        if self.user_data.action_history.len() > 14 {
            self.user_data.action_history.remove(0);
        }
        self.user_data.total_actions_recorded += 1;
        if self.settings.persist_action_history {
            self.mark_dirty();
        }
    }

    pub fn set_category(&mut self, category: Category) {
        if self.user_data.selected_category != category {
            self.user_data.selected_category = category;
            if self.settings.remember_last_category {
                self.mark_dirty();
            }
        }
    }

    pub fn flush_now(&mut self) {
        self.dirty_since = None;
        self.sync_state = SyncState::Saving;
        let _ = self.tx.send(PersistJob::SaveAll {
            bootstrap_path: self.bootstrap_path.clone(),
            user_data_dir: PathBuf::from(&self.settings.user_data_dir),
            cache_dir: PathBuf::from(&self.settings.cache_dir),
            settings: self.settings.clone(),
            user_data: self.user_data.clone(),
        });
    }

    pub fn clear_cache(&mut self) {
        let _ = self.tx.send(PersistJob::ClearCache {
            cache_dir: PathBuf::from(&self.settings.cache_dir),
        });
    }

    pub fn clear_temp(&mut self) {
        let _ = self.tx.send(PersistJob::ClearTemp {
            temp_dir: PathBuf::from(&self.settings.temp_dir),
        });
    }

    pub fn reset_defaults(&mut self) {
        self.settings = AppSettings::default();
        self.mark_dirty();
    }

    pub fn poll(&mut self) {
        while let Ok(res) = self.rx.try_recv() {
            match res {
                PersistResult::Saved { cache_bytes } => {
                    self.cache_bytes = cache_bytes;
                    if self.dirty_since.is_none() {
                        self.sync_state = SyncState::Synced;
                    }
                    self.last_error = None;
                }
                PersistResult::CacheCleared => {
                    self.cache_bytes = 0;
                    self.last_error = None;
                }
                PersistResult::TempCleared => {
                    self.last_error = None;
                }
                PersistResult::Error(err) => {
                    self.sync_state = SyncState::Error;
                    self.last_error = Some(err);
                }
            }
        }

        if let Some(since) = self.dirty_since {
            let debounce = Duration::from_millis(self.settings.sync_debounce_ms.max(50));
            if since.elapsed() >= debounce {
                self.flush_now();
            }
        }
    }
}

fn default_base_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("StableDownloadManager")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".stable_download_manager")
    } else {
        PathBuf::from(".sdm_data")
    }
}

fn default_temp_dir_string() -> String {
    default_base_dir().join("temp").to_string_lossy().into_owned()
}

fn default_download_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join("Downloads")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join("Downloads")
    } else {
        PathBuf::from("Downloads")
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let data = fs::read(path).ok()?;
    serde_json::from_slice(&data).ok()
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn save_all_atomic(
    bootstrap_path: &Path,
    user_data_dir: &Path,
    cache_dir: &Path,
    settings: &AppSettings,
    user_data: &UserData,
) -> PersistResult {
    if let Err(e) = fs::create_dir_all(cache_dir) {
        return PersistResult::Error(format!("cache dir: {e}"));
    }
    if let Err(e) = write_json_atomic(bootstrap_path, settings) {
        return PersistResult::Error(format!("bootstrap: {e}"));
    }
    if let Err(e) = write_json_atomic(&user_data_dir.join("settings.json"), settings) {
        return PersistResult::Error(format!("settings: {e}"));
    }
    if let Err(e) = write_json_atomic(&user_data_dir.join("user_data.json"), user_data) {
        return PersistResult::Error(format!("user_data: {e}"));
    }
    let cache_bytes = dir_size_bytes(cache_dir)
        + dir_size_bytes(Path::new(&settings.temp_dir))
        + part_files_size_bytes(Path::new(&settings.download_dir));
    PersistResult::Saved { cache_bytes }
}

fn part_files_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".part")
                    || lower.ends_with(".ytdl")
                    || lower.ends_with(".sdm_part")
                {
                    if let Ok(meta) = entry.metadata() {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    total
}

fn clear_cache_dir(cache_dir: &Path) -> PersistResult {
    clear_dir_contents(cache_dir, "cache", PersistResult::CacheCleared)
}

fn clear_dir_contents(dir: &Path, label: &str, ok_result: PersistResult) -> PersistResult {
    if dir.exists() {
        if let Err(e) = fs::remove_dir_all(dir) {
            return PersistResult::Error(format!("clear {label}: {e}"));
        }
    }
    if let Err(e) = fs::create_dir_all(dir) {
        return PersistResult::Error(format!("recreate {label}: {e}"));
    }
    ok_result
}

fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}
