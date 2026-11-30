<#
.SYNOPSIS
    Installs Stable Download Manager from the latest GitHub Release (or local build).
.EXAMPLE
    irm https://raw.githubusercontent.com/IfazIslam/stable_download_manager/main/install.ps1 | iex
#>
param(
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\StableDownloadManager",
    [switch]$NoShortcut,
    [switch]$SkipPythonDeps
)

$ErrorActionPreference = "Stop"
$Repo = "IfazIslam/stable_download_manager"
$ZipUrl = "https://github.com/$Repo/releases/latest/download/StableDownloadManager-win64.zip"

Write-Host "=== Stable Download Manager Installer ===" -ForegroundColor Cyan
Write-Host "Target directory: $InstallDir"

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

$LocalExe = Join-Path $PSScriptRoot "target\release\stable_download_manager.exe"
if ($PSScriptRoot -and (Test-Path $LocalExe)) {
    Write-Host "Installing from local release build..." -ForegroundColor Green
    Copy-Item $LocalExe (Join-Path $InstallDir "stable_download_manager.exe") -Force
    $LocalSetup = Join-Path $PSScriptRoot "target\release\stable_download_manager_setup.exe"
    if (Test-Path $LocalSetup) {
        Copy-Item $LocalSetup (Join-Path $InstallDir "uninstall.exe") -Force
    }
    foreach ($dir in @("scripts", "extensions")) {
        $src = Join-Path $PSScriptRoot $dir
        if (Test-Path $src) {
            Copy-Item $src $InstallDir -Recurse -Force
        }
    }
} else {
    Write-Host "Downloading latest release from GitHub ($Repo)..." -ForegroundColor Green
    $TempZip = Join-Path $env:TEMP "StableDownloadManager-win64.zip"
    Invoke-WebRequest -Uri $ZipUrl -OutFile $TempZip -UseBasicParsing
    Expand-Archive -Path $TempZip -DestinationPath $InstallDir -Force
    Remove-Item $TempZip -Force -ErrorAction SilentlyContinue
    $SetupInDir = Join-Path $InstallDir "stable_download_manager_setup.exe"
    if (Test-Path $SetupInDir) {
        Copy-Item $SetupInDir (Join-Path $InstallDir "uninstall.exe") -Force
    }
}

$AppExe = Join-Path $InstallDir "stable_download_manager.exe"
$UninstExe = Join-Path $InstallDir "uninstall.exe"

if (-not $NoShortcut) {
    $ws = New-Object -ComObject WScript.Shell
    $sm = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Stable Download Manager"
    New-Item -ItemType Directory -Force -Path $sm | Out-Null
    $s1 = $ws.CreateShortcut((Join-Path $sm "Stable Download Manager.lnk"))
    $s1.TargetPath = $AppExe
    $s1.WorkingDirectory = $InstallDir
    $s1.Save()

    if (Test-Path $UninstExe) {
        $s2 = $ws.CreateShortcut((Join-Path $sm "Uninstall Stable Download Manager.lnk"))
        $s2.TargetPath = $UninstExe
        $s2.Arguments = "--uninstall"
        $s2.WorkingDirectory = $InstallDir
        $s2.Save()
    }

    $dt = [Environment]::GetFolderPath("Desktop")
    $s3 = $ws.CreateShortcut((Join-Path $dt "Stable Download Manager.lnk"))
    $s3.TargetPath = $AppExe
    $s3.WorkingDirectory = $InstallDir
    $s3.Save()
}

# Register Windows Apps & Features entry
$RegKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StableDownloadManager"
New-Item -Path $RegKey -Force | Out-Null
Set-ItemProperty -Path $RegKey -Name "DisplayName" -Value "Stable Download Manager"
Set-ItemProperty -Path $RegKey -Name "Publisher" -Value "IfazIslam"
Set-ItemProperty -Path $RegKey -Name "InstallLocation" -Value $InstallDir
if (Test-Path $UninstExe) {
    Set-ItemProperty -Path $RegKey -Name "UninstallString" -Value "`"$UninstExe`" --uninstall"
}
Set-ItemProperty -Path $RegKey -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $RegKey -Name "NoRepair" -Value 1 -Type DWord

if (-not $SkipPythonDeps) {
    if (Get-Command python -ErrorAction SilentlyContinue) {
        Write-Host "Installing/updating Python dependencies (yt-dlp, imageio-ffmpeg)..." -ForegroundColor Cyan
        python -m pip install --quiet --upgrade yt-dlp imageio-ffmpeg
    } else {
        Write-Host "Note: Python not found in PATH. Install Python 3.10+ and run: pip install yt-dlp imageio-ffmpeg" -ForegroundColor Yellow
    }
}

Write-Host "`nInstallation complete! Launch from Desktop/Start Menu or run:" -ForegroundColor Green
Write-Host "  `"$AppExe`""
