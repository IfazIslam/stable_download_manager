# Stable Download Manager — Project Progress

**Tech Stack:** Rust (`edition = "2024"`) · `eframe` / `egui` `0.31`

---

## Completed

### 1. Project Setup & Windowing
- [x] Initialized Cargo package `stable_download_manager` in `Cargo.toml`.
- [x] Switched to `eframe` (`0.31`) with a borderless, transparent, rounded-corner window (`with_decorations(false)`, `with_transparent(true)`, `WINDOW_CORNER_RADIUS = 10`).
- [x] Implemented edge and corner window resizing (`handle_window_resize`) plus title bar dragging and double-click maximize/restore.

### 2. Terminal Theme & Typography
- [x] Configured monospace terminal typography across both `FontFamily::Monospace` and `FontFamily::Proportional` (`setup_terminal_theme`).
- [x] Applied a neutral dark gray terminal color palette (`BG_WINDOW`, `BG_SURFACE`, `BG_TOOLBAR`, `BG_HOVER`, `BG_ACTIVE`, `BORDER_HIGHLIGHT`, `ACCENT_PRIMARY`) with grayed highlights and no emojis.

### 3. Custom Title Bar & Hover-Switchable Menus
- [x] Built a custom 34px title bar (`render_title_bar`) with:
  - Custom vector download badge logo on the left (`draw_logo`).
  - Centered `"Stable Download Manager"` title.
  - Compact `24x20` rounded-square `-`, `[]`, and `X` caption buttons on the right (`small_caption_button`) with hover states.
- [x] Added `File`, `Task`, `Tools`, and `Help` menu buttons right after the logo with hover-switchable dropdowns (`render_dropdown_menu`):
  - **File:** `New Download`, `Exit`
  - **Task:** `Start Queue`, `Stop Queue`, `Stop All`, `Delete`
  - **Tools:** `Download Browsers Integration`, `Per Host Settings`, `Settings`
  - **Help:** `Documentation`, `Keyboard Shortcuts`, `Check for Updates`, `About`

### 4. Main Window Controls & Categorical File Manager
- [x] Added standalone top action buttons (`render_action_buttons`) with custom vector icons (`draw_toolbar_icon`) and hover/active states:
  - `New Download`, `Resume`, `Pause`, `Start Queue`, `Stop Queue`, `Queue`, `Stop All`, `Delete`, `Settings`
- [x] Added a left categorical file manager sidebar (`render_sidebar`) with custom vector icons (`draw_category_icon`):
  - **Categories:** `Main`, `Compressed`, `Programs`, `Videos`, `Musics`, `Pictures`, `Document`
  - **Status:** `Unfinished`, `Finished`, `Queues`
- [x] Connected category selection and button/menu actions to the main `DOWNLOADS // <CATEGORY>` view and terminal log output.

### 5. Modular Architecture, Local-First Sync & Settings Page
- [x] Split monolithic `src/main.rs` into clean modules: `theme.rs`, `icons.rs`, `config.rs`, `settings_view.rs`, `app.rs`, and `main.rs`.
- [x] Implemented `LocalStore` (`src/config.rs`) for zero-blocking local-first state updates with debounced background-thread atomic JSON persistence (`settings.json`, `user_data.json`, `bootstrap.json`).
- [x] Built a dedicated Settings page (`src/settings_view.rs`) accessible from the `Settings` button and `Tools -> Settings`, supporting `Browse...` folder picker buttons (`rfd`) for custom cache store directory, user data directory, and download directory, plus sync debounce, max cache size, manual `Flush Sync Now`, `Clear Cache`, download defaults, and user-data tracking preferences.

### 6. Python YouTube Downloader, New Download Modal & Browser Extensions Section
- [x] Added `scripts/downloader.py` using `yt_dlp` + `imageio_ffmpeg` fallback (`ffmpeg_location`) for maximum resolution (`bv*+ba/b/bv*`, merged to MP4) with `continuedl: True` for `.part` resume, emitting JSON progress/finished/error events over stdout.
- [x] Added `src/downloader.rs` (`DownloadManager`, `DownloadItem`, `DownloadStatus`) to spawn/stop/resume Python download workers and stream live downloaded bytes, total size, percentage, and speed into the main panel.
- [x] Built the **New Download** modal (`render_new_download_modal`) with URL input, clipboard **Paste** (`arboard`), **Start Download**, and **Cancel** buttons.
- [x] Updated the main downloads panel (`render_downloads_view`) with progress bars, downloaded/total size, live speed, status badges, and working **Stop** / **Resume** / **Delete** controls.
- [x] Added the **Browser Extensions (Chrome & Firefox)** section (`src/browser_view.rs`, `BrowserExtensionSettings` in `src/config.rs`) accessible from `Tools -> Download Browsers Integration` and the left sidebar.

### 7. IDM-Style Separate Download Window, `All` Category & Per-Download Directory
- [x] Added `All` category (`Category::All`) to the left sidebar (`src/icons.rs`, `src/app.rs`) so clicking `All` shows every download.
- [x] Added `detect_category` (`src/downloader.rs`) to auto-categorize YouTube/video URLs and downloaded filenames into `Videos`, `Musics`, `Compressed`, `Programs`, `Pictures`, or `Document`.
- [x] Added an editable **Save to directory** field and `Browse...` folder picker button (`rfd`) inside the **New Download** modal (`render_new_download_modal`).
- [x] Added a separate, movable, centered desktop **Download Progress** window (`render_download_popups` using `show_viewport_immediate`) with custom `-`, `[]`, `X` buttons, progress bar, downloaded/total bytes, live speed, and **Stop Download** / **Resume** / **Close** controls while keeping the item synced in the main window.

### 8. Multi-Stream Progress Fix & First-Run Internet Permission
- [x] Fixed `scripts/downloader.py` so `yt_dlp` `progress_hooks` `finished` events per-stream do not prematurely complete the download; `finished` is now emitted only after `ydl.download()` and `postprocessor_hooks` (`ffmpeg` merge) complete, reporting the final merged filename and exact file size on disk.
- [x] Added `internet_access_granted: Option<bool>` to `AppSettings` (`src/config.rs`), a first-run **Internet Access Permission** modal (`render_internet_permission_modal` in `src/app.rs`) that saves the choice immediately to `settings.json`, and an **Allow Internet Access** toggle in `src/settings_view.rs`.

### 9. Chunked Downloads, Clean JSON Progress & Wider URL Dialog
- [x] Added `"noprogress": True`, `QuietLogger`, `"concurrent_fragment_downloads": 8`, and `"http_chunk_size": 10 MiB` in `scripts/downloader.py` so `yt_dlp` never pollutes stdout with `\r[download]` lines and downloads in parallel chunks.
- [x] Hardened stdout JSON parsing in `src/downloader.rs` (`find('{')`) so progress events never drop.
- [x] Widened the **New Download** modal (`680px` max) and the floating **Download Progress** window (`560x250`).

- [x] Fixed Windows `charmap` (`cp1252`) encoding error on Unicode filenames by forcing UTF-8 (`PYTHONUTF8=1`, `PYTHONIOENCODING=utf-8`, `sys.stdout.reconfigure`) and `ensure_ascii=True` JSON output.

### 10. Temp/Chunks Directory, Resolution Selector, Popup Fix & Finish Alerts
- [x] Added `temp_dir` to `AppSettings` (`src/config.rs`) and a **Temp / Chunks Dir** picker in Settings (`src/settings_view.rs`); `scripts/downloader.py` now uses `yt_dlp` `paths: {"home": out_dir, "temp": temp_dir}` so partial/chunk files stay in `temp_dir` and only the final merged file is placed in `out_dir`.
- [x] Added `--analyze` link analysis in `scripts/downloader.py` and `analyze_url_async` in `src/downloader.rs`; pasting or analyzing a URL in the **New Download** modal fetches the title and available video resolutions (`ComboBox` selector).
- [x] Fixed the floating **Download Progress** window (`render_download_popups`) by pinning **Stop Download** / **Resume** / **Close** to `TopBottomPanel::bottom` and truncating long titles/URLs so buttons never clip outside the window.
- [x] Added `Download Finished!` status, an in-app dismissible notification banner, and a non-blocking Windows balloon notification (`send_windows_notification`) when downloads complete.

---

## Upcoming / To-Do

- [ ] **New Download Dialog:** URL input, destination folder picker, filename detection, and category auto-assignment.
- [ ] **Download Engine:** Async HTTP/HTTPS segmented downloading, resume/pause support, speed/ETA calculation, and retry handling.
- [ ] **Queue & Scheduler:** Concurrent download limits, queue start/stop, and `Stop All` / `Delete` actions.
- [ ] **Download Table:** Interactive list of downloads with progress bars, file size, speed, status, and per-item context actions.
- [ ] **Settings & Per-Host Config:** Connection limits, default download paths, proxy/user-agent, and per-host throttling.
- [ ] **Browser Integration:** Native messaging / extension bridge for capturing browser downloads.
