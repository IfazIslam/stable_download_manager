<#
.SYNOPSIS
    Builds release binaries and packages dist/StableDownloadManager-win64.zip for GitHub Releases.
#>
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "Building release binaries..." -ForegroundColor Cyan
cargo build --release

$DistDir = Join-Path $Root "dist"
$StageDir = Join-Path $DistDir "StableDownloadManager"
$ZipPath = Join-Path $DistDir "StableDownloadManager-win64.zip"

if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item "target\release\stable_download_manager.exe" $StageDir
Copy-Item "target\release\stable_download_manager_setup.exe" $StageDir
Copy-Item "scripts" $StageDir -Recurse
Copy-Item "extensions" $StageDir -Recurse
if (Test-Path "README.md") { Copy-Item "README.md" $StageDir }
if (Test-Path "LICENSE") { Copy-Item "LICENSE" $StageDir }
if (Test-Path "install.ps1") { Copy-Item "install.ps1" $StageDir }
if (Test-Path "uninstall.ps1") { Copy-Item "uninstall.ps1" $StageDir }

Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath -Force
Copy-Item "target\release\stable_download_manager_setup.exe" (Join-Path $DistDir "stable_download_manager_setup.exe") -Force

Write-Host "`nPackaged release artifacts:" -ForegroundColor Green
Write-Host "  ZIP:   $ZipPath"
Write-Host "  Setup: $(Join-Path $DistDir 'stable_download_manager_setup.exe')"
