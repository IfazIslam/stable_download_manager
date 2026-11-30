<#
.SYNOPSIS
    Uninstalls Stable Download Manager cleanly from the terminal.
.EXAMPLE
    irm https://raw.githubusercontent.com/IfazIslam/stable_download_manager/main/uninstall.ps1 | iex
    .\uninstall.ps1 -RemoveUserData
#>
param(
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\StableDownloadManager",
    [switch]$RemoveUserData,
    [switch]$KeepUserData
)

$ErrorActionPreference = "SilentlyContinue"
Write-Host "=== Uninstalling Stable Download Manager ===" -ForegroundColor Cyan

Get-Process stable_download_manager -ErrorAction SilentlyContinue | Stop-Process -Force

$sm = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Stable Download Manager"
if (Test-Path $sm) { Remove-Item $sm -Recurse -Force }

$dt = Join-Path ([Environment]::GetFolderPath("Desktop")) "Stable Download Manager.lnk"
if (Test-Path $dt) { Remove-Item $dt -Force }

$RegKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StableDownloadManager"
if (Test-Path $RegKey) { Remove-Item $RegKey -Force }

if (Test-Path $InstallDir) {
    Remove-Item $InstallDir -Recurse -Force
    Write-Host "Removed program files: $InstallDir" -ForegroundColor Green
}

$UserDataDir = Join-Path $env:LOCALAPPDATA "StableDownloadManager"
if (Test-Path $UserDataDir) {
    $shouldRemove = $RemoveUserData.IsPresent
    if (-not $RemoveUserData -and -not $KeepUserData) {
        $ans = Read-Host "Remove user settings, cache, and download history at $UserDataDir? (y/N)"
        $shouldRemove = ($ans -eq "y" -or $ans -eq "Y")
    }
    if ($shouldRemove) {
        Remove-Item $UserDataDir -Recurse -Force
        Write-Host "Removed user data: $UserDataDir" -ForegroundColor Green
    } else {
        Write-Host "Kept user data at: $UserDataDir" -ForegroundColor Yellow
    }
}

Write-Host "Uninstall complete." -ForegroundColor Green
