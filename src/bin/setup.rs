#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Sense, Stroke,
    StrokeKind, TextEdit, Vec2,
};

const GITHUB_ZIP_URL: &str =
    "https://github.com/IfazIslam/stable_download_manager/releases/latest/download/StableDownloadManager-win64.zip";

#[derive(Clone, Copy, PartialEq, Eq)]
enum WizardStep {
    Welcome,
    Options,
    Working,
    Done,
}

enum WorkerMsg {
    Log(String),
    Finished(Result<String, String>),
}

struct SetupApp {
    is_uninstall: bool,
    step: WizardStep,
    install_dir: String,
    create_desktop_shortcut: bool,
    create_start_menu: bool,
    install_python_deps: bool,
    remove_user_data: bool,
    logs: Vec<String>,
    result_msg: Option<(String, bool)>,
    worker_rx: Option<Receiver<WorkerMsg>>,
    folder_rx: Option<Receiver<PathBuf>>,
}

impl SetupApp {
    fn new() -> Self {
        let exe_name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
            .unwrap_or_default();
        let has_uninstall_flag = std::env::args().any(|a| a == "--uninstall" || a == "/uninstall");
        let is_uninstall = has_uninstall_flag || exe_name.contains("uninstall");

        let default_install_dir = if is_uninstall {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
                .unwrap_or_else(default_program_dir)
        } else {
            default_program_dir()
        };

        Self {
            is_uninstall,
            step: WizardStep::Welcome,
            install_dir: default_install_dir,
            create_desktop_shortcut: true,
            create_start_menu: true,
            install_python_deps: true,
            remove_user_data: false,
            logs: Vec::new(),
            result_msg: None,
            worker_rx: None,
            folder_rx: None,
        }
    }

    fn start_install(&mut self) {
        self.step = WizardStep::Working;
        self.logs.clear();
        self.result_msg = None;

        let target = PathBuf::from(self.install_dir.trim());
        let desktop = self.create_desktop_shortcut;
        let start_menu = self.create_start_menu;
        let py_deps = self.install_python_deps;
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            let res = run_install_pipeline(&target, desktop, start_menu, py_deps, &tx);
            let _ = tx.send(WorkerMsg::Finished(res));
        });
    }

    fn start_uninstall(&mut self) {
        self.step = WizardStep::Working;
        self.logs.clear();
        self.result_msg = None;

        let target = PathBuf::from(self.install_dir.trim());
        let remove_data = self.remove_user_data;
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            let res = run_uninstall_pipeline(&target, remove_data, &tx);
            let _ = tx.send(WorkerMsg::Finished(res));
        });
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.folder_rx {
            if let Ok(path) = rx.try_recv() {
                self.install_dir = path.to_string_lossy().into_owned();
                self.folder_rx = None;
            }
        }
        if let Some(rx) = &self.worker_rx {
            let mut finished = false;
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    WorkerMsg::Log(line) => self.logs.push(line),
                    WorkerMsg::Finished(Ok(msg)) => {
                        self.result_msg = Some((msg, false));
                        self.step = WizardStep::Done;
                        finished = true;
                    }
                    WorkerMsg::Finished(Err(err)) => {
                        self.result_msg = Some((err, true));
                        self.step = WizardStep::Done;
                        finished = true;
                    }
                }
            }
            if finished {
                self.worker_rx = None;
            }
        }
    }
}

fn hidden_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn default_program_dir() -> String {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local)
            .join("Programs")
            .join("StableDownloadManager")
            .to_string_lossy()
            .into_owned()
    } else {
        r"C:\StableDownloadManager".to_owned()
    }
}

fn default_user_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("StableDownloadManager")
    } else {
        PathBuf::from(".sdm_data")
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn run_install_pipeline(
    target: &Path,
    desktop: bool,
    start_menu: bool,
    py_deps: bool,
    tx: &mpsc::Sender<WorkerMsg>,
) -> Result<String, String> {
    let log = |m: &str| {
        let _ = tx.send(WorkerMsg::Log(m.to_owned()));
    };

    log(&format!("Preparing install directory: {}", target.display()));
    fs::create_dir_all(target).map_err(|e| format!("Cannot create install dir: {e}"))?;

    let setup_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let source_dir = setup_exe.parent().unwrap_or_else(|| Path::new("."));
    let local_app_exe = [
        source_dir.join("stable_download_manager.exe"),
        PathBuf::from("target").join("release").join("stable_download_manager.exe"),
    ]
    .into_iter()
    .find(|p| p.exists());
    let local_zip = [
        source_dir.join("StableDownloadManager-win64.zip"),
        PathBuf::from("dist").join("StableDownloadManager-win64.zip"),
    ]
    .into_iter()
    .find(|p| p.exists());

    if let Some(app_src) = local_app_exe {
        log("Copying local application files...");
        fs::copy(&app_src, target.join("stable_download_manager.exe"))
            .map_err(|e| format!("Failed to copy executable: {e}"))?;
        let base = app_src.parent().unwrap_or(source_dir);
        for folder in ["scripts", "extensions"] {
            let src_f = if base.join(folder).exists() {
                base.join(folder)
            } else {
                PathBuf::from(folder)
            };
            if src_f.exists() {
                copy_dir_recursive(&src_f, &target.join(folder))
                    .map_err(|e| format!("Failed to copy {folder}: {e}"))?;
            }
        }
    } else if let Some(zip_src) = local_zip {
        log("Extracting local release package...");
        let ps_unzip = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            zip_src.to_string_lossy(),
            target.to_string_lossy()
        );
        let out = hidden_cmd("powershell")
            .args(["-NoProfile", "-Command", &ps_unzip])
            .output()
            .map_err(|e| format!("Failed to extract local ZIP: {e}"))?;
        if !out.status.success() {
            return Err("Could not extract the local release ZIP package.".to_owned());
        }
    } else {
        log("Downloading latest release package from GitHub...");
        let zip_path = std::env::temp_dir().join("sdm_release_win64.zip");
        let ps_dl = format!(
            "Invoke-WebRequest -Uri '{GITHUB_ZIP_URL}' -OutFile '{}' -UseBasicParsing; \
             Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            zip_path.to_string_lossy(),
            zip_path.to_string_lossy(),
            target.to_string_lossy()
        );
        let out = hidden_cmd("powershell")
            .args(["-NoProfile", "-Command", &ps_dl])
            .output()
            .map_err(|e| format!("Failed to run downloader: {e}"))?;
        if !out.status.success() {
            return Err(
                "No local package found and no published GitHub Release is available yet.\n\
                 Run setup from the dist\\ folder or publish a v* release on GitHub first."
                    .to_owned(),
            );
        }
        let _ = fs::remove_file(&zip_path);
    }

    log("Installing uninstaller...");
    let _ = fs::copy(&setup_exe, target.join("uninstall.exe"));

    let app_exe = target.join("stable_download_manager.exe");
    let uninst_exe = target.join("uninstall.exe");

    if start_menu {
        log("Creating Start Menu shortcuts...");
        let ps = format!(
            "$sm = Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Stable Download Manager'; \
             New-Item -ItemType Directory -Force -Path $sm | Out-Null; \
             $ws = New-Object -ComObject WScript.Shell; \
             $s1 = $ws.CreateShortcut((Join-Path $sm 'Stable Download Manager.lnk')); \
             $s1.TargetPath = '{}'; $s1.WorkingDirectory = '{}'; $s1.Save(); \
             $s2 = $ws.CreateShortcut((Join-Path $sm 'Uninstall Stable Download Manager.lnk')); \
             $s2.TargetPath = '{}'; $s2.Arguments = '--uninstall'; $s2.WorkingDirectory = '{}'; $s2.Save()",
            app_exe.to_string_lossy(),
            target.to_string_lossy(),
            uninst_exe.to_string_lossy(),
            target.to_string_lossy()
        );
        let _ = hidden_cmd("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output();
    }

    if desktop {
        log("Creating Desktop shortcut...");
        let ps = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $dt = [Environment]::GetFolderPath('Desktop'); \
             $s = $ws.CreateShortcut((Join-Path $dt 'Stable Download Manager.lnk')); \
             $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Save()",
            app_exe.to_string_lossy(),
            target.to_string_lossy()
        );
        let _ = hidden_cmd("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output();
    }

    log("Registering Windows Apps & Features uninstaller...");
    let reg_ps = format!(
        "$key = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\StableDownloadManager'; \
         New-Item -Path $key -Force | Out-Null; \
         Set-ItemProperty -Path $key -Name 'DisplayName' -Value 'Stable Download Manager'; \
         Set-ItemProperty -Path $key -Name 'DisplayVersion' -Value '{}'; \
         Set-ItemProperty -Path $key -Name 'Publisher' -Value 'IfazIslam'; \
         Set-ItemProperty -Path $key -Name 'InstallLocation' -Value '{}'; \
         Set-ItemProperty -Path $key -Name 'UninstallString' -Value '\"{}\" --uninstall'; \
         Set-ItemProperty -Path $key -Name 'NoModify' -Value 1 -Type DWord; \
         Set-ItemProperty -Path $key -Name 'NoRepair' -Value 1 -Type DWord",
        env!("CARGO_PKG_VERSION"),
        target.to_string_lossy(),
        uninst_exe.to_string_lossy()
    );
    let _ = hidden_cmd("powershell")
        .args(["-NoProfile", "-Command", &reg_ps])
        .output();

    if py_deps {
        let sys_ok = hidden_cmd("python")
            .args(["-c", "import yt_dlp, imageio_ffmpeg"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        if !sys_ok {
            let sys_py_exists = hidden_cmd("python")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);

            if sys_py_exists {
                log("Installing yt-dlp & imageio-ffmpeg...");
                let _ = hidden_cmd("python")
                    .args(["-m", "pip", "install", "--quiet", "--upgrade", "yt-dlp", "imageio-ffmpeg"])
                    .output();
            } else {
                log("Python not found — downloading isolated embedded runtime...");
                let py_dir = target.join("runtime").join("python");
                let _ = fs::create_dir_all(&py_dir);
                let py_exe = py_dir.join("python.exe");
                if !py_exe.exists() {
                    let ps_embed = format!(
                        "$pyDir = '{}'; \
                         $pyZip = Join-Path $env:TEMP 'sdm_py312_embed.zip'; \
                         $getPip = Join-Path $env:TEMP 'sdm_get_pip.py'; \
                         Invoke-WebRequest -Uri 'https://www.python.org/ftp/python/3.12.8/python-3.12.8-embed-amd64.zip' -OutFile $pyZip -UseBasicParsing; \
                         Expand-Archive -Path $pyZip -DestinationPath $pyDir -Force; \
                         $pth = Join-Path $pyDir 'python312._pth'; \
                         if (Test-Path $pth) {{ (Get-Content $pth) -replace '#import site','import site' | Set-Content $pth }}; \
                         Invoke-WebRequest -Uri 'https://bootstrap.pypa.io/get-pip.py' -OutFile $getPip -UseBasicParsing; \
                         & (Join-Path $pyDir 'python.exe') $getPip --no-warn-script-location; \
                         Remove-Item $pyZip, $getPip -Force -ErrorAction SilentlyContinue",
                        py_dir.to_string_lossy()
                    );
                    let _ = hidden_cmd("powershell")
                        .args(["-NoProfile", "-Command", &ps_embed])
                        .output();
                }
                if py_exe.exists() {
                    log("Installing yt-dlp & imageio-ffmpeg into embedded runtime...");
                    let _ = hidden_cmd(&py_exe.to_string_lossy())
                        .args(["-m", "pip", "install", "--quiet", "--upgrade", "yt-dlp", "imageio-ffmpeg"])
                        .output();
                }
            }
        }
    }

    log("Installation complete!");
    Ok("Stable Download Manager has been installed successfully.".to_owned())
}

fn run_uninstall_pipeline(
    target: &Path,
    remove_user_data: bool,
    tx: &mpsc::Sender<WorkerMsg>,
) -> Result<String, String> {
    let log = |m: &str| {
        let _ = tx.send(WorkerMsg::Log(m.to_owned()));
    };

    log("Stopping running application if open...");
    let _ = hidden_cmd("taskkill")
        .args(["/F", "/IM", "stable_download_manager.exe"])
        .output();

    log("Removing Start Menu & Desktop shortcuts...");
    let ps = "\
        $sm = Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Stable Download Manager'; \
        if (Test-Path $sm) { Remove-Item $sm -Recurse -Force }; \
        $dt = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Stable Download Manager.lnk'; \
        if (Test-Path $dt) { Remove-Item $dt -Force }; \
        $key = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\StableDownloadManager'; \
        if (Test-Path $key) { Remove-Item $key -Force }";
    let _ = hidden_cmd("powershell")
        .args(["-NoProfile", "-Command", ps])
        .output();

    if remove_user_data {
        let user_dir = default_user_data_dir();
        if user_dir.exists() {
            log("Removing user data, settings, and history...");
            let _ = fs::remove_dir_all(&user_dir);
        }
    } else {
        log("Keeping user settings and download history.");
    }

    if target.exists() {
        log("Scheduling removal of program files...");
        let target_str = target.to_string_lossy().to_string();
        let cleanup = format!("timeout /t 2 /nobreak >nul & rmdir /s /q \"{target_str}\"");
        let _ = hidden_cmd("cmd").args(["/c", &cleanup]).spawn();
    }

    log("Uninstall complete!");
    Ok("Stable Download Manager has been uninstalled.".to_owned())
}

fn setup_button(ui: &mut egui::Ui, label: &str, primary: bool) -> egui::Response {
    let bg = if primary {
        Color32::from_rgba_unmultiplied(66, 135, 235, 55)
    } else {
        Color32::from_rgb(33, 37, 46)
    };
    let border = if primary {
        Color32::from_rgb(122, 174, 240)
    } else {
        Color32::from_rgb(56, 64, 78)
    };
    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let desired = Vec2::new(galley.size().x + 24.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let draw_bg = if resp.hovered() {
        Color32::from_rgb(48, 58, 76)
    } else {
        bg
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), draw_bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if primary {
            Color32::from_rgb(148, 194, 248)
        } else {
            Color32::from_rgb(234, 238, 245)
        },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if self.worker_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(Color32::from_rgb(19, 21, 26))
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;

                let title = if self.is_uninstall {
                    "Uninstall Stable Download Manager"
                } else {
                    "Stable Download Manager Setup"
                };
                ui.label(
                    egui::RichText::new(title)
                        .font(FontId::proportional(18.0))
                        .strong()
                        .color(Color32::from_rgb(122, 174, 240)),
                );
                ui.label(
                    egui::RichText::new(format!("Version v{}", env!("CARGO_PKG_VERSION")))
                        .font(FontId::proportional(12.0))
                        .color(Color32::from_rgb(144, 154, 170)),
                );
                ui.separator();

                match (self.is_uninstall, self.step) {
                    (false, WizardStep::Welcome) => {
                        ui.label(
                            egui::RichText::new(
                                "Welcome to the Stable Download Manager Setup Wizard.\n\n\
                                 This will install:\n\
                                 • Stable Download Manager desktop application\n\
                                 • YouTube, Facebook, Instagram & direct file download engine\n\
                                 • Chromium (Brave/Chrome) & Firefox (Zen/Firefox) browser extensions\n\
                                 • Windows Start Menu shortcut & Apps & Features uninstaller",
                            )
                            .font(FontId::proportional(13.0))
                            .color(Color32::from_rgb(230, 234, 242)),
                        );
                        ui.add_space(16.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if setup_button(ui, "Next >", true).clicked() {
                                self.step = WizardStep::Options;
                            }
                            if setup_button(ui, "Cancel", false).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    (false, WizardStep::Options) => {
                        ui.label(
                            egui::RichText::new("Install Location:")
                                .font(FontId::proportional(12.5))
                                .color(Color32::from_rgb(200, 208, 220)),
                        );
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 100.0).max(200.0);
                            ui.add(
                                TextEdit::singleline(&mut self.install_dir)
                                    .desired_width(w)
                                    .font(FontId::proportional(12.5)),
                            );
                            if setup_button(ui, "Browse...", false).clicked() {
                                let initial = PathBuf::from(&self.install_dir);
                                let (tx, rx) = mpsc::channel();
                                self.folder_rx = Some(rx);
                                thread::spawn(move || {
                                    let mut d = rfd::FileDialog::new();
                                    if initial.exists() {
                                        d = d.set_directory(&initial);
                                    }
                                    if let Some(p) = d.pick_folder() {
                                        let _ = tx.send(p);
                                    }
                                });
                            }
                        });

                        ui.checkbox(&mut self.create_desktop_shortcut, "Create Desktop shortcut");
                        ui.checkbox(&mut self.create_start_menu, "Create Start Menu shortcuts");
                        ui.checkbox(
                            &mut self.install_python_deps,
                            "Install/update Python yt-dlp & imageio-ffmpeg",
                        );

                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if setup_button(ui, "Install", true).clicked() {
                                self.start_install();
                            }
                            if setup_button(ui, "< Back", false).clicked() {
                                self.step = WizardStep::Welcome;
                            }
                        });
                    }
                    (true, WizardStep::Welcome | WizardStep::Options) => {
                        ui.label(
                            egui::RichText::new(format!(
                                "This will remove Stable Download Manager from:\n{}",
                                self.install_dir
                            ))
                            .font(FontId::proportional(13.0))
                            .color(Color32::from_rgb(230, 234, 242)),
                        );
                        ui.checkbox(
                            &mut self.remove_user_data,
                            "Also delete my settings, cache, and download history (uncheck to keep user data)",
                        );
                        ui.add_space(16.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if setup_button(ui, "Uninstall", true).clicked() {
                                self.start_uninstall();
                            }
                            if setup_button(ui, "Cancel", false).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    (_, WizardStep::Working) => {
                        ui.label(
                            egui::RichText::new("Please wait...")
                                .font(FontId::proportional(13.5))
                                .color(Color32::from_rgb(122, 174, 240)),
                        );
                        for line in &self.logs {
                            ui.label(
                                egui::RichText::new(line)
                                    .font(FontId::monospace(11.5))
                                    .color(Color32::from_rgb(180, 190, 205)),
                            );
                        }
                    }
                    (_, WizardStep::Done) => {
                        if let Some((msg, is_err)) = &self.result_msg {
                            let col = if *is_err {
                                Color32::from_rgb(242, 108, 114)
                            } else {
                                Color32::from_rgb(92, 214, 146)
                            };
                            ui.label(
                                egui::RichText::new(msg)
                                    .font(FontId::proportional(13.5))
                                    .strong()
                                    .color(col),
                            );
                        }
                        if !self.is_uninstall {
                            ui.label(
                                egui::RichText::new(
                                    "Tip: Open Browser Extensions inside the app to install the Brave/Chrome or Zen/Firefox extension.",
                                )
                                .font(FontId::proportional(12.0))
                                .color(Color32::from_rgb(154, 164, 180)),
                            );
                        }
                        ui.add_space(16.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if setup_button(ui, "Finish", true).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if !self.is_uninstall
                                && setup_button(ui, "Launch App", true).clicked()
                            {
                                let app_exe =
                                    PathBuf::from(&self.install_dir).join("stable_download_manager.exe");
                                let _ = Command::new(app_exe).spawn();
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                }
            });
    }
}

fn main() -> eframe::Result {
    let icon = egui::IconData {
        rgba: include_bytes!("../../assets/icon64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Stable Download Manager Setup")
            .with_icon(icon)
            .with_inner_size([540.0, 380.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "Stable Download Manager Setup",
        options,
        Box::new(|_cc| Ok(Box::new(SetupApp::new()))),
    )
}
