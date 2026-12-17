#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_DIR="$PROJECT_DIR/dist/flatpak"

cd "$PROJECT_DIR"
mkdir -p "$OUT_DIR"

flatpak-builder --force-clean --repo="$OUT_DIR/repo" "$OUT_DIR/build-dir" "$PROJECT_DIR/packaging/flatpak/com.private.RustyCutPro.yml"
flatpak build-bundle "$OUT_DIR/repo" "$OUT_DIR/RustyCutPro.flatpak" com.private.RustyCutPro
echo "Built Flatpak bundle: $OUT_DIR/RustyCutPro.flatpak"
echo "Install with: flatpak install --user $OUT_DIR/RustyCutPro.flatpak"
