#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
RUST_TARGET="${1:-x86_64-unknown-linux-gnu}"
OUT_DIR="$PROJECT_DIR/installers/linux"

case "$RUST_TARGET" in
  x86_64-unknown-linux-gnu)      APP_ARCH="x86_64" ;;
  i686-unknown-linux-gnu)        APP_ARCH="i686" ;;
  aarch64-unknown-linux-gnu)     APP_ARCH="aarch64" ;;
  armv7-unknown-linux-gnueabihf) APP_ARCH="armhf" ;;
  *)
    echo "Unsupported target: $RUST_TARGET"
    exit 1
    ;;
esac

APPDIR="$OUT_DIR/RustyCutPro-${APP_ARCH}.AppDir"
OUT_APPIMAGE="$OUT_DIR/RustyCutPro-1.0.0-Linux-${APP_ARCH}.AppImage"

cd "$PROJECT_DIR"
echo "Building rusty-cut-pro ($RUST_TARGET / $APP_ARCH) for Linux AppImage..."
cargo build --release --target "$RUST_TARGET"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin"
mkdir -p "$APPDIR/usr/share/applications"
mkdir -p "$APPDIR/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$APPDIR/usr/share/icons/hicolor/512x512/apps"

cp "$PROJECT_DIR/target/$RUST_TARGET/release/rusty-cut-pro" "$APPDIR/usr/bin/rusty-cut-pro"
chmod +x "$APPDIR/usr/bin/rusty-cut-pro"
cp "$PROJECT_DIR/assets/icon-256.png" "$APPDIR/rusty-cut-pro.png"
cp "$PROJECT_DIR/assets/icon-256.png" "$APPDIR/.DirIcon"
cp "$PROJECT_DIR/assets/icon-256.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/rusty-cut-pro.png"
cp "$PROJECT_DIR/assets/icon.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/rusty-cut-pro.png"

cat > "$APPDIR/rusty-cut-pro.desktop" << 'EOF'
[Desktop Entry]
Name=Rusty Cut Pro
Comment=Non-linear video editor built in Rust
Exec=rusty-cut-pro
Icon=rusty-cut-pro
Type=Application
Categories=AudioVideo;Video;AudioVideoEditing;
Terminal=false
StartupWMClass=rusty-cut-pro
EOF
cp "$APPDIR/rusty-cut-pro.desktop" "$APPDIR/usr/share/applications/rusty-cut-pro.desktop"

cat > "$APPDIR/AppRun" << 'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/rusty-cut-pro" "$@"
EOF
chmod +x "$APPDIR/AppRun"

if command -v appimagetool >/dev/null 2>&1; then
    ARCH="$APP_ARCH" appimagetool "$APPDIR" "$OUT_APPIMAGE"
    echo "Built AppImage: $OUT_APPIMAGE"
else
    echo "AppDir prepared at: $APPDIR"
fi
