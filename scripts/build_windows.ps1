$ErrorActionPreference = "Stop"
$ProjectDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $ProjectDir

Write-Host "Building Final Cut Pro Rust for Windows..."
Write-Host "Ensure ffmpeg.exe is installed and on your PATH."
cargo build --release
Write-Host "Executable ready at: $ProjectDir\target\release\final-cut-pro-rust.exe"
