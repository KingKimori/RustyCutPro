#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

cd "$PROJECT_DIR"
echo "Building Final Cut Pro Rust for Linux ($(uname -m))..."
echo "Ensure ffmpeg and ALSA/GTK3 dev libraries are installed (e.g. apt install ffmpeg libasound2-dev libgtk-3-dev)."
cargo build --release
echo "Binary ready at: $PROJECT_DIR/target/release/final-cut-pro-rust"
