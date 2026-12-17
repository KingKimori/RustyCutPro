# Rusty Cut Pro — Automatic Windows Installer Bootstrapper
# Auto-detects x64 / ARM64 / x86, lets the user choose default OS drive or a custom folder
# (e.g. an external SSD or secondary hard drive), and launches the matching Setup.exe.

param(
    [string]$Version = "1.0.0",
    [string]$InstallDir = "",
    [string]$InstallerBaseUrl = ""
)

$ErrorActionPreference = "Stop"

Write-Host "==========================================================" -ForegroundColor DarkYellow
Write-Host "  Rusty Cut Pro v$Version — Automatic Windows Installer" -ForegroundColor White
Write-Host "==========================================================" -ForegroundColor DarkYellow

# 1. Auto-detect CPU architecture
$arch = switch ($env:PROCESSOR_ARCHITECTURE.ToUpper()) {
    "ARM64" { "arm64" }
    "AMD64" { "x64" }
    default { "x86" }
}
Write-Host "Detected Windows CPU architecture: $arch"

# 2. Default OS drive vs custom install location (e.g. external SSD)
$defaultDir = Join-Path $env:ProgramFiles "Rusty Cut Pro"
if ([string]::IsNullOrWhiteSpace($InstallDir)) {
    Write-Host ""
    Write-Host "Where would you like to install Rusty Cut Pro?"
    Write-Host "  1) Default OS drive ($defaultDir) [recommended]"
    Write-Host "  2) Custom folder (e.g. external SSD or another drive)"
    $choice = Read-Host "Choose [1/2] (default 1)"
    if ($choice -eq "2") {
        $custom = Read-Host "Enter full install path (e.g. D:\Apps\Rusty Cut Pro)"
        if (-not [string]::IsNullOrWhiteSpace($custom)) {
            $InstallDir = $custom
        } else {
            $InstallDir = $defaultDir
        }
    } else {
        $InstallDir = $defaultDir
    }
}

$exeName = "RustyCutPro-$Version-Windows-$arch-Setup.exe"
$localPath = Join-Path $PSScriptRoot $exeName

if (Test-Path $localPath) {
    $setupPath = $localPath
    Write-Host "Using local installer: $setupPath"
} elseif (-not [string]::IsNullOrWhiteSpace($InstallerBaseUrl)) {
    $setupPath = Join-Path $env:TEMP $exeName
    $downloadUrl = "$($InstallerBaseUrl.TrimEnd('/'))/$exeName"
    Write-Host "Downloading $exeName..."
    Invoke-WebRequest -Uri $downloadUrl -OutFile $setupPath
} else {
    Write-Host "Place $exeName next to this script (or pass -InstallerBaseUrl) and run again." -ForegroundColor Yellow
    exit 1
}

Write-Host "Launching installer (target: $InstallDir)..."
Start-Process -FilePath $setupPath -ArgumentList "/DIR=`"$InstallDir`"" -Wait
Write-Host "Done!" -ForegroundColor Green
