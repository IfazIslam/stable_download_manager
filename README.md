# Stable Download Manager

A fast, local-first Windows desktop download manager built with **Rust (`eframe` / `egui`)** and **Python (`yt-dlp` + `ffmpeg`)**, featuring YouTube, Facebook, Instagram, and direct file downloading, browser extensions for **Chromium (Brave / Chrome)** and **Firefox (Zen / Firefox)**, a GUI Setup/Uninstaller wizard, and built-in GitHub auto-updates.

---

## Features

- **Multi-Source Download Engine**:
  - **YouTube, Facebook & Instagram**: Automatic link analysis, quality/resolution selector (4K, 2K, 1080p, 720p, Audio Only), and chunked fragment downloads.
  - **Direct File Downloads**: Resumable HTTP/HTTPS downloads (`.zip`, `.pdf`, `.exe`, `.iso`, etc.) with `Range` resume support and isolated temporary chunk storage.
- **Modern Dual-Theme UI**:
  - **Dark** & **Light** themes with customizable **Accent Colors** (`Blue`, `Teal`, `Emerald`, `Amber`).
  - Smooth animations, line-style status-colored progress indicators, title-bar Search popover, and draggable separate **Download Progress** window.
- **IDM / AB Download Manager Workflow**:
  - Auto-categorization (`Videos`, `Musics`, `Compressed`, `Programs`, `Pictures`, `Document`), **Queues & Concurrency Scheduler**, right-click context menu (**Properties** with size & duration, **Open Folder**, **Copy URL**, **Delete List Only** vs **Delete File & List**).
- **Browser Extensions (Brave, Chrome, Zen Browser, Firefox)**:
  - Native **Download** buttons directly on **YouTube**, **Facebook**, and **Instagram** video/reel players.
  - Automatic browser download interception + popup with **Paste & Send** and **Grab Current Tab**.
- **Built-in GitHub Auto-Updater**:
  - **Help → Check for Updates** checks `IfazIslam/stable_download_manager` GitHub Releases and updates the app automatically.

---

## Installation

### Option 1: GUI Setup Wizard (Recommended)
1. Download **`stable_download_manager_setup.exe`** (or **`StableDownloadManager-win64.zip`**) from the [Releases](https://github.com/IfazIslam/stable_download_manager/releases) page.
2. Run `stable_download_manager_setup.exe` and follow the **Next → Next → Install** wizard.
3. Choose your install directory, Desktop/Start Menu shortcuts, and Python dependency setup (`yt-dlp` & `imageio-ffmpeg`).
4. Once installed, Stable Download Manager is registered in **Windows Apps & Features** with a full uninstaller.

### Option 2: Terminal One-Liner (PowerShell)
Install directly from GitHub via PowerShell:
```powershell
irm https://raw.githubusercontent.com/IfazIslam/stable_download_manager/main/install.ps1 | iex
```

### Option 3: Portable ZIP
1. Download `StableDownloadManager-win64.zip` from [Releases](https://github.com/IfazIslam/stable_download_manager/releases).
2. Extract it anywhere and run `stable_download_manager.exe` (keep `scripts/` and `extensions/` in the same folder).

### Zero External Prerequisites
- **Windows 10 / 11 (x64)** — that's it!
- Both the **GUI Setup Wizard** (`stable_download_manager_setup.exe`) and the **Terminal Installer** (`install.ps1`) automatically set up an isolated embedded runtime (`yt-dlp` + `ffmpeg`) inside the app's `runtime\python\` folder if Python is not already installed on your PC. Nothing is added to your global PATH, and everything is removed cleanly on uninstall.

---

## Browser Extension Setup Guide

Since the extensions are packaged locally (not on the Chrome Web Store / Mozilla Add-ons), load them directly from the `extensions/` folder:

### Brave / Google Chrome (Chromium)
1. In the app, open **Browser Extensions** (sidebar or **Tools → Browser Extensions**) and click **Install in Brave** / **Install in Chrome** (or **Open Folder** to open `extensions/chromium/`).
2. Open `brave://extensions/` or `chrome://extensions/`.
3. Enable **Developer mode** (top-right toggle).
4. Click **Load unpacked** and select the `extensions/chromium` folder (or drag & drop the folder onto the extensions page).

### Zen Browser / Mozilla Firefox (Gecko)
1. In the app, open **Browser Extensions** and click **Install in Zen Browser** / **Install in Firefox** (or **Open Folder** to open `extensions/firefox/`).
2. Open `about:debugging#/runtime/this-firefox`.
3. Click **Load Temporary Add-on...**.
4. Select `manifest.json` inside `extensions/firefox/`.

---

## Updating

- **In-App**: Go to **Help → Check for Updates** (pre-configured for `IfazIslam/stable_download_manager`). If a newer GitHub Release is available, click **Download & Update Now** to automatically download and apply the update.
- **Terminal**: Re-run the PowerShell installer command above to update in place.

---

## Uninstalling

### Option 1: GUI Uninstaller (Windows Apps & Features / Start Menu)
1. Open **Windows Settings → Apps → Installed apps** and uninstall **Stable Download Manager** (or run `uninstall.exe --uninstall` from the install folder / Start Menu).
2. Choose whether to **Keep my settings and download history** or **Remove all user data**, then click **Uninstall**.

### Option 2: Terminal Uninstall (PowerShell)
```powershell
# Interactive prompt (asks whether to keep or remove user data):
irm https://raw.githubusercontent.com/IfazIslam/stable_download_manager/main/uninstall.ps1 | iex

# Or remove everything non-interactively:
.\uninstall.ps1 -RemoveUserData
```

---

## Developer Build & Release Workflow

1. **Develop & Test**:
   ```powershell
   cargo check
   cargo run --release
   ```
2. **Compile & Package Locally**:
   ```powershell
   ./scripts/package_release.ps1
   ```
   This builds `stable_download_manager.exe` and `stable_download_manager_setup.exe`, and packages `dist/StableDownloadManager-win64.zip`.
3. **Publish a GitHub Release**:
   - Tag and push a release (`git tag v0.1.0 && git push origin v0.1.0`) to trigger the [GitHub Actions Release Workflow](.github/workflows/release.yml) automatically, **or** upload `dist/StableDownloadManager-win64.zip` and `dist/stable_download_manager_setup.exe` manually to **GitHub → Releases**.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + N` | New Download |
| `Ctrl + F` | Toggle Search |
| `Ctrl + ,` | Open Settings |
| `Space` | Pause / Resume selected download |
| `Delete` | Delete selected download |
| `Esc` | Close active modal or menu |

---

## License

[MIT](LICENSE)
