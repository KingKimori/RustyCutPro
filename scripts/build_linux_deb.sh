#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="1.0.0"
RUST_TARGET="${1:-x86_64-unknown-linux-gnu}"
OUT_DIR="$PROJECT_DIR/installers/linux"

case "$RUST_TARGET" in
  x86_64-unknown-linux-gnu)    DEB_ARCH="amd64" ;;
  i686-unknown-linux-gnu)      DEB_ARCH="i386" ;;
  aarch64-unknown-linux-gnu)   DEB_ARCH="arm64" ;;
  armv7-unknown-linux-gnueabihf) DEB_ARCH="armhf" ;;
  *)
    echo "Unsupported target: $RUST_TARGET"
    exit 1
    ;;
esac

PKG_NAME="rusty-cut-pro"
STAGE_DIR="$OUT_DIR/${PKG_NAME}_${VERSION}_${DEB_ARCH}"
OUT_DEB="$OUT_DIR/${PKG_NAME}_${VERSION}_${DEB_ARCH}.deb"

cd "$PROJECT_DIR"
echo "Building rusty-cut-pro ($RUST_TARGET / $DEB_ARCH) for Linux (.deb)..."
cargo build --release --target "$RUST_TARGET"

rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR/DEBIAN"
mkdir -p "$STAGE_DIR/usr/bin"
mkdir -p "$STAGE_DIR/usr/share/applications"
mkdir -p "$STAGE_DIR/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$STAGE_DIR/usr/share/icons/hicolor/512x512/apps"

cp "$PROJECT_DIR/target/$RUST_TARGET/release/rusty-cut-pro" "$STAGE_DIR/usr/bin/rusty-cut-pro"
chmod 755 "$STAGE_DIR/usr/bin/rusty-cut-pro"
cp "$PROJECT_DIR/assets/icon-256.png" "$STAGE_DIR/usr/share/icons/hicolor/256x256/apps/rusty-cut-pro.png"
cp "$PROJECT_DIR/assets/icon.png" "$STAGE_DIR/usr/share/icons/hicolor/512x512/apps/rusty-cut-pro.png"

cat > "$STAGE_DIR/usr/share/applications/rusty-cut-pro.desktop" << 'EOF'
[Desktop Entry]
Name=Rusty Cut Pro
Comment=Cross-platform Magnetic Timeline video editor built in Rust
Exec=rusty-cut-pro
Icon=rusty-cut-pro
Type=Application
Categories=AudioVideo;Video;AudioVideoEditing;
Terminal=false
StartupWMClass=rusty-cut-pro
EOF

cat > "$STAGE_DIR/DEBIAN/control" << EOF
Package: rusty-cut-pro
Version: $VERSION
Section: video
Priority: optional
Architecture: $DEB_ARCH
Depends: libc6, libasound2, libgtk-3-0, ffmpeg
Maintainer: Rusty Cut Pro Contributors
Description: Rusty Cut Pro - Non-linear Magnetic Timeline video editor built in Rust
 Cross-platform video editor featuring Magnetic Timeline, Green Screen Keyer,
 Color Wheels, LUTs, Audio Mixing, and GPU-accelerated FFmpeg export.
EOF

dpkg-deb --build "$STAGE_DIR" "$OUT_DEB"
rm -rf "$STAGE_DIR"
echo "Built Debian/Ubuntu installer: $OUT_DEB"
