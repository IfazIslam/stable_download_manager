use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct CapturedDownload {
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub format_spec: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[allow(dead_code)]
    #[serde(default)]
    pub auto_start: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Default,
    Chrome,
    Brave,
    Firefox,
    Zen,
}

impl BrowserKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default Browser",
            Self::Chrome => "Google Chrome",
            Self::Brave => "Brave Browser",
            Self::Firefox => "Mozilla Firefox",
            Self::Zen => "Zen Browser",
        }
    }

    pub fn is_firefox_engine(self) -> bool {
        matches!(self, Self::Firefox | Self::Zen)
    }
}

pub fn detect_default_browser() -> BrowserKind {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(out) = Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
                "/v",
                "ProgId",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            if text.contains("zen") {
                return BrowserKind::Zen;
            }
            if text.contains("firefox") {
                return BrowserKind::Firefox;
            }
            if text.contains("brave") {
                return BrowserKind::Brave;
            }
            if text.contains("chrome") {
                return BrowserKind::Chrome;
            }
        }
        // Fallback: check which supported browser is installed
        for kind in [
            BrowserKind::Zen,
            BrowserKind::Brave,
            BrowserKind::Firefox,
            BrowserKind::Chrome,
        ] {
            if browser_exe_candidates(kind).iter().any(|p| p.exists()) {
                return kind;
            }
        }
    }
    BrowserKind::Default
}

pub fn install_extension_for_browser(kind: BrowserKind) -> Result<String, String> {
    let resolved = if kind == BrowserKind::Default {
        detect_default_browser()
    } else {
        kind
    };

    let ext_root = locate_extensions_dir();
    let abs_root = std::fs::canonicalize(&ext_root).unwrap_or(ext_root);

    if resolved.is_firefox_engine() {
        let ff_dir = abs_root.join("firefox");
        let manifest_path = ff_dir.join("manifest.json");
        let clean_manifest = manifest_path
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned();
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(clean_manifest.clone());
        }
        launch_browser(resolved, "about:debugging#/runtime/this-firefox")?;
        crate::downloader::open_download_folder(&ff_dir.to_string_lossy(), Some("manifest.json"));
        Ok(format!(
            "Opened {} to Add-on Debugging and opened the extension folder. Click 'Load Temporary Add-on...' and select manifest.json (path copied).",
            resolved.label()
        ))
    } else {
        let ch_dir = abs_root.join("chromium");
        let clean_ch = ch_dir
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned();
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(clean_ch.clone());
        }
        let target_url = if resolved == BrowserKind::Brave {
            "brave://extensions/"
        } else {
            "chrome://extensions/"
        };
        launch_browser(resolved, target_url)?;
        crate::downloader::open_download_folder(&clean_ch, None);
        Ok(format!(
            "Opened {} extensions page and the Chromium extension folder. Enable Developer Mode and click 'Load unpacked' (or drag & drop the folder).",
            resolved.label()
        ))
    }
}

pub fn start_local_bridge(
    port: u16,
    ctx: Option<eframe::egui::Context>,
) -> Receiver<CapturedDownload> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let addr = format!("127.0.0.1:{port}");
        let Ok(listener) = TcpListener::bind(&addr) else {
            return;
        };
        for stream in listener.incoming().flatten() {
            let tx_clone = tx.clone();
            let ctx_clone = ctx.clone();
            thread::spawn(move || {
                handle_connection(stream, &tx_clone, ctx_clone.as_ref());
            });
        }
    });
    rx
}

fn handle_connection(
    mut stream: TcpStream,
    tx: &mpsc::Sender<CapturedDownload>,
    ctx: Option<&eframe::egui::Context>,
) {
    let mut buf = [0u8; 16384];
    let Ok(n) = stream.read(&mut buf) else {
        return;
    };
    if n == 0 {
        return;
    }

    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let request_line = lines.next().unwrap_or("");

    if request_line.starts_with("OPTIONS ") {
        send_http(&mut stream, "204 No Content", "");
        return;
    }

    if request_line.starts_with("GET /ping") {
        send_http(&mut stream, "200 OK", r#"{"ok":true,"app":"Stable Download Manager"}"#);
        return;
    }

    if request_line.starts_with("POST /capture") {
        if let Some((_, body)) = req.split_once("\r\n\r\n").or_else(|| req.split_once("\n\n")) {
            let trimmed = body.trim().trim_end_matches('\0');
            if let Ok(captured) = serde_json::from_str::<CapturedDownload>(trimmed) {
                if !captured.url.trim().is_empty() {
                    let _ = tx.send(captured);
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                    send_http(&mut stream, "200 OK", r#"{"ok":true,"queued":true}"#);
                    return;
                }
            }
        }
        send_http(&mut stream, "400 Bad Request", r#"{"ok":false,"error":"invalid payload"}"#);
        return;
    }

    send_http(&mut stream, "404 Not Found", r#"{"ok":false}"#);
}

fn send_http(stream: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

pub fn launch_browser(kind: BrowserKind, url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        if kind == BrowserKind::Default {
            Command::new("cmd")
                .args(["/c", "start", "", url])
                .spawn()
                .map_err(|e| format!("Failed to open default browser: {e}"))?;
            return Ok(());
        }

        let candidates = browser_exe_candidates(kind);
        for path in &candidates {
            if path.exists() {
                Command::new(path)
                    .arg(url)
                    .spawn()
                    .map_err(|e| format!("Failed to launch {}: {e}", kind.label()))?;
                return Ok(());
            }
        }

        Err(format!(
            "{} not found in standard install locations. Checked {} path(s).",
            kind.label(),
            candidates.len()
        ))
    }
    #[cfg(not(windows))]
    {
        let _ = (kind, url);
        Err("Browser launching is only configured for Windows".to_owned())
    }
}

#[cfg(windows)]
fn browser_exe_candidates(kind: BrowserKind) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_owned());
    let pf86 =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_owned());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();

    match kind {
        BrowserKind::Chrome => {
            out.push(PathBuf::from(&pf).join(r"Google\Chrome\Application\chrome.exe"));
            out.push(PathBuf::from(&pf86).join(r"Google\Chrome\Application\chrome.exe"));
            if !local.is_empty() {
                out.push(PathBuf::from(&local).join(r"Google\Chrome\Application\chrome.exe"));
            }
        }
        BrowserKind::Brave => {
            out.push(PathBuf::from(&pf).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
            out.push(
                PathBuf::from(&pf86).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            );
            if !local.is_empty() {
                out.push(
                    PathBuf::from(&local).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
                );
            }
        }
        BrowserKind::Firefox => {
            out.push(PathBuf::from(&pf).join(r"Mozilla Firefox\firefox.exe"));
            out.push(PathBuf::from(&pf86).join(r"Mozilla Firefox\firefox.exe"));
        }
        BrowserKind::Zen => {
            out.push(PathBuf::from(&pf).join(r"Zen Browser\zen.exe"));
            if !local.is_empty() {
                out.push(PathBuf::from(&local).join(r"Zen Browser\zen.exe"));
                out.push(PathBuf::from(&local).join(r"Programs\Zen Browser\zen.exe"));
            }
        }
        BrowserKind::Default => {}
    }
    out
}

pub fn locate_extensions_dir() -> PathBuf {
    let local = PathBuf::from("extensions");
    if local.exists() {
        return local;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join("extensions");
            if beside.exists() {
                return beside;
            }
        }
    }
    local
}

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub latest_version: String,
    #[allow(dead_code)]
    pub release_notes: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    #[allow(dead_code)]
    pub html_url: String,
}

pub fn check_github_update_async(repo: String) -> Receiver<Result<UpdateInfo, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let cleaned = repo
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_start_matches("http://github.com/")
            .trim_matches('/');
        if !cleaned.contains('/') {
            let _ = tx.send(Err("Enter a valid GitHub repo (e.g. owner/stable_download_manager)".to_owned()));
            return;
        }
        let latest_url = format!("https://github.com/{cleaned}/releases/latest");
        let ps = format!(
            "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
             $req = [System.Net.HttpWebRequest]::Create('{latest_url}'); \
             $req.Method = 'HEAD'; \
             $req.AllowAutoRedirect = $false; \
             $req.UserAgent = 'StableDownloadManager'; \
             $req.Timeout = 12000; \
             try {{ $resp = $req.GetResponse() }} catch [System.Net.WebException] {{ $resp = $_.Exception.Response }}; \
             $loc = if ($resp) {{ $resp.Headers['Location'] }} else {{ '' }}; \
             if ($resp) {{ $resp.Close() }}; \
             $tag = if ($loc -match '/releases/tag/([^/?#]+)') {{ $matches[1] }} else {{ '' }}; \
             $dl = if ($tag) {{ 'https://github.com/{cleaned}/releases/download/' + $tag + '/StableDownloadManager-win64.zip' }} else {{ $null }}; \
             [PSCustomObject]@{{ \
               tag = $tag; \
               notes = ''; \
               html_url = if ($tag) {{ 'https://github.com/{cleaned}/releases/tag/' + $tag }} else {{ '' }}; \
               dl_url = $dl; \
               asset_name = if ($tag) {{ 'StableDownloadManager-win64.zip' }} else {{ $null }} \
             }} | ConvertTo-Json -Compress"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(s.trim()) {
                    let info = UpdateInfo {
                        latest_version: v["tag"].as_str().unwrap_or("").to_owned(),
                        release_notes: v["notes"].as_str().unwrap_or("").to_owned(),
                        download_url: v["dl_url"].as_str().map(|x| x.to_owned()),
                        asset_name: v["asset_name"].as_str().map(|x| x.to_owned()),
                        html_url: v["html_url"].as_str().unwrap_or("").to_owned(),
                    };
                    let _ = tx.send(Ok(info));
                } else {
                    let _ = tx.send(Err("Failed to parse GitHub release response".to_owned()));
                }
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                let _ = tx.send(Err(if err.is_empty() {
                    "No GitHub releases found or network error".to_owned()
                } else {
                    err
                }));
            }
            Err(e) => {
                let _ = tx.send(Err(format!("Failed to check updates: {e}")));
            }
        }
    });
    rx
}

#[derive(Clone, Debug)]
pub enum UpdateApplyEvent {
    Progress { stage: String, fraction: f32 },
    Done(Result<String, String>),
}

pub fn apply_github_update_async(
    dl_url: String,
    asset_name: String,
    temp_dir: String,
) -> Receiver<UpdateApplyEvent> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let exe_path = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                let _ = tx.send(UpdateApplyEvent::Done(Err(format!(
                    "Cannot locate executable: {e}"
                ))));
                return;
            }
        };
        let stage_dir = PathBuf::from(&temp_dir).join("self_update");
        let _ = std::fs::create_dir_all(&stage_dir);
        let target_file = stage_dir.join(&asset_name);

        let _ = tx.send(UpdateApplyEvent::Progress {
            stage: "Connecting to release server...".to_owned(),
            fraction: 0.05,
        });

        let target_esc = target_file.to_string_lossy().replace('\'', "''");
        let url_esc = dl_url.replace('\'', "''");
        let ps = format!(
            "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
             $req = [System.Net.HttpWebRequest]::Create('{url_esc}'); \
             $req.UserAgent = 'StableDownloadManager'; \
             $req.AllowAutoRedirect = $true; \
             $req.Timeout = 120000; \
             $resp = $req.GetResponse(); \
             $total = $resp.ContentLength; \
             $in = $resp.GetResponseStream(); \
             $out = [System.IO.File]::Create('{target_esc}'); \
             $buf = New-Object byte[] 65536; \
             $readTotal = 0L; \
             $lastPct = -1; \
             while (($n = $in.Read($buf, 0, $buf.Length)) -gt 0) {{ \
               $out.Write($buf, 0, $n); \
               $readTotal += $n; \
               if ($total -gt 0) {{ \
                 $pct = [int](($readTotal * 100) / $total); \
                 if ($pct -ne $lastPct) {{ Write-Output \"PCT:$pct\"; $lastPct = $pct }} \
               }} \
             }}; \
             $out.Close(); $in.Close(); $resp.Close()"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(UpdateApplyEvent::Done(Err(format!("Update failed: {e}"))));
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if let Some(p_str) = line.trim().strip_prefix("PCT:") {
                    if let Ok(pct) = p_str.parse::<f32>() {
                        let _ = tx.send(UpdateApplyEvent::Progress {
                            stage: format!("Downloading update... {pct:.0}%"),
                            fraction: (pct / 100.0).clamp(0.0, 0.90),
                        });
                    }
                }
            }
        }

        match child.wait_with_output() {
            Ok(out) if out.status.success() => {
                let _ = tx.send(UpdateApplyEvent::Progress {
                    stage: "Installing update...".to_owned(),
                    fraction: 0.95,
                });
                #[cfg(windows)]
                {
                    let exe_str = exe_path.to_string_lossy().replace('\'', "''");
                    let file_str = target_file.to_string_lossy().replace('\'', "''");
                    let ps1_path = stage_dir.join("update.ps1");
                    let script = if asset_name.to_ascii_lowercase().ends_with(".zip") {
                        let extract_dir = stage_dir.join("extracted");
                        let ext_str = extract_dir.to_string_lossy().replace('\'', "''");
                        let exe_dir = exe_path
                            .parent()
                            .map(|p| p.to_string_lossy().replace('\'', "''"))
                            .unwrap_or_default();
                        format!(
                            "Start-Sleep -Seconds 1\r\n\
                             Expand-Archive -Path '{file_str}' -DestinationPath '{ext_str}' -Force\r\n\
                             $bin = Get-ChildItem -Path '{ext_str}' -Filter 'stable_download_manager.exe' -Recurse | Select-Object -First 1\r\n\
                             if ($bin) {{ for ($i=0; $i -lt 15; $i++) {{ try {{ Copy-Item $bin.FullName '{exe_str}' -Force; break }} catch {{ Start-Sleep -Milliseconds 300 }} }} }}\r\n\
                             if (Test-Path '{ext_str}\\scripts') {{ Copy-Item '{ext_str}\\scripts\\*' '{exe_dir}\\scripts' -Recurse -Force -ErrorAction SilentlyContinue }}\r\n\
                             if (Test-Path '{ext_str}\\extensions') {{ Copy-Item '{ext_str}\\extensions\\*' '{exe_dir}\\extensions' -Recurse -Force -ErrorAction SilentlyContinue }}\r\n\
                             Start-Process '{exe_str}'\r\n"
                        )
                    } else {
                        format!(
                            "Start-Sleep -Seconds 1\r\n\
                             for ($i=0; $i -lt 15; $i++) {{ try {{ Copy-Item '{file_str}' '{exe_str}' -Force; break }} catch {{ Start-Sleep -Milliseconds 300 }} }}\r\n\
                             Start-Process '{exe_str}'\r\n"
                        )
                    };
                    if std::fs::write(&ps1_path, script).is_ok() {
                        use std::os::windows::process::CommandExt;
                        let _ = Command::new("powershell")
                            .args([
                                "-NoProfile",
                                "-WindowStyle",
                                "Hidden",
                                "-ExecutionPolicy",
                                "Bypass",
                                "-File",
                                &ps1_path.to_string_lossy(),
                            ])
                            .creation_flags(0x0800_0000)
                            .spawn();
                        let _ = tx.send(UpdateApplyEvent::Progress {
                            stage: "Restarting...".to_owned(),
                            fraction: 1.0,
                        });
                        let _ = tx.send(UpdateApplyEvent::Done(Ok(
                            "Update downloaded! Restarting app...".to_owned(),
                        )));
                        return;
                    }
                }
                let _ = tx.send(UpdateApplyEvent::Done(Ok(format!(
                    "Downloaded update to {}",
                    target_file.to_string_lossy()
                ))));
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                let _ = tx.send(UpdateApplyEvent::Done(Err(format!(
                    "Update download failed: {err}"
                ))));
            }
            Err(e) => {
                let _ = tx.send(UpdateApplyEvent::Done(Err(format!("Update failed: {e}"))));
            }
        }
    });
    rx
}
