param(
    [ValidateSet("x64", "x86", "arm64")]
    [string]$TargetArch = "x64"
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ProjectDir = Split-Path -Parent $ScriptDir
$OutDir = Join-Path $ProjectDir "installers\windows"

$RustTarget = switch ($TargetArch) {
    "x64"   { "x86_64-pc-windows-msvc" }
    "x86"   { "i686-pc-windows-msvc" }
    "arm64" { "aarch64-pc-windows-msvc" }
}

Set-Location $ProjectDir
Write-Host "Building Rusty Cut Pro ($TargetArch / $RustTarget) for Windows..."
cargo build --release --target $RustTarget

$StageDir = Join-Path $OutDir $TargetArch
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
Copy-Item (Join-Path $ProjectDir "target\$RustTarget\release\rusty-cut-pro.exe") (Join-Path $StageDir "RustyCutPro.exe") -Force
Copy-Item (Join-Path $ProjectDir "assets\icon.ico") (Join-Path $StageDir "RustyCutPro.ico") -Force

$Iscc = Get-Command "iscc.exe" -ErrorAction SilentlyContinue
if (-not $Iscc -and (Test-Path "C:\Program Files (x86)\Inno Setup 6\ISCC.exe")) {
    $Iscc = Get-Command "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
}
if ($Iscc) {
    Write-Host "Building Windows Setup Installer (.exe) for $TargetArch..."
    & $Iscc.Source "/DArchName=$TargetArch" (Join-Path $ScriptDir "windows_installer.iss")
    Write-Host "Built Installer: $(Join-Path $OutDir "RustyCutPro-1.0.0-Windows-$TargetArch-Setup.exe")"
} else {
    Write-Host "Built Standalone EXE: $(Join-Path $StageDir 'RustyCutPro.exe') (Install Inno Setup 6 to also build Setup.exe)"
}
