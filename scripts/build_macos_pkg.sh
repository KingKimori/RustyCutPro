#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
APP_NAME="Rusty Cut Pro.app"
APP_DIR="$PROJECT_DIR/$APP_NAME"
ARCH_NAME="${1:-$(uname -m)}"
OUT_DIR="$PROJECT_DIR/installers/macos"
PKG_PATH="$OUT_DIR/RustyCutPro-1.0.0-macOS-${ARCH_NAME}.pkg"
STAGE_DIR="$(mktemp -d)"

trap 'rm -rf "$STAGE_DIR"' EXIT

bash "$SCRIPT_DIR/build_macos_app.sh"

mkdir -p "$OUT_DIR"
rm -f "$PKG_PATH"
cp -R "$APP_DIR" "$STAGE_DIR/$APP_NAME"

echo "Building macOS .pkg installer at $PKG_PATH..."
pkgbuild \
  --root "$STAGE_DIR" \
  --install-location /Applications \
  --identifier com.private.rustycutpro \
  --version 1.0.0 \
  "$PKG_PATH"

echo "Built: $PKG_PATH"
