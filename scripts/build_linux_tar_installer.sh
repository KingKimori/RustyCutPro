#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="1.0.0"
RUST_TARGET="${1:-x86_64-unknown-linux-gnu}"
OUT_DIR="$PROJECT_DIR/installers/linux"

case "$RUST_TARGET" in
  x86_64-unknown-linux-gnu)      ARCH_LABEL="x86_64" ;;
  i686-unknown-linux-gnu)        ARCH_LABEL="x86-32bit" ;;
  aarch64-unknown-linux-gnu)     ARCH_LABEL="arm64" ;;
  armv7-unknown-linux-gnueabihf) ARCH_LABEL="armv7-32bit" ;;
  *)
    echo "Unsupported target: $RUST_TARGET"
    exit 1
    ;;
esac

BUNDLE_NAME="RustyCutPro-${VERSION}-Linux-${ARCH_LABEL}"
STAGE_DIR="$OUT_DIR/$BUNDLE_NAME"
TAR_PATH="$OUT_DIR/${BUNDLE_NAME}.tar.gz"

cd "$PROJECT_DIR"
echo "Building interactive Linux installer tarball ($RUST_TARGET)..."
cargo build --release --target "$RUST_TARGET"

rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR/bin" "$STAGE_DIR/icons"
cp "$PROJECT_DIR/target/$RUST_TARGET/release/rusty-cut-pro" "$STAGE_DIR/bin/rusty-cut-pro"
chmod 755 "$STAGE_DIR/bin/rusty-cut-pro"
cp "$PROJECT_DIR/assets/icon-256.png" "$STAGE_DIR/icons/rusty-cut-pro-256.png"
cp "$PROJECT_DIR/assets/icon.png" "$STAGE_DIR/icons/rusty-cut-pro-512.png"

cat > "$STAGE_DIR/install.sh" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEFAULT_PREFIX="$HOME/.local"
PREFIX=""

for arg in "$@"; do
  case "$arg" in
    --prefix=*) PREFIX="${arg#*=}" ;;
  esac
done

if [ -z "$PREFIX" ]; then
  echo "============================================"
  echo "  Rusty Cut Pro v1.0.0 — Linux Installer"
  echo "============================================"
  read -r -p "Install directory [$DEFAULT_PREFIX]: " USER_PREFIX
  PREFIX="${USER_PREFIX:-$DEFAULT_PREFIX}"
fi

mkdir -p "$PREFIX/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps" "$HOME/.local/share/icons/hicolor/512x512/apps"
cp "$HERE/bin/rusty-cut-pro" "$PREFIX/bin/rusty-cut-pro"
chmod 755 "$PREFIX/bin/rusty-cut-pro"
cp "$HERE/icons/rusty-cut-pro-256.png" "$HOME/.local/share/icons/hicolor/256x256/apps/rusty-cut-pro.png"
cp "$HERE/icons/rusty-cut-pro-512.png" "$HOME/.local/share/icons/hicolor/512x512/apps/rusty-cut-pro.png"

cat > "$HOME/.local/share/applications/rusty-cut-pro.desktop" << DESKTOP
[Desktop Entry]
Name=Rusty Cut Pro
Comment=Cross-platform Magnetic Timeline video editor built in Rust
Exec=$PREFIX/bin/rusty-cut-pro
Icon=rusty-cut-pro
Type=Application
Categories=AudioVideo;Video;AudioVideoEditing;
Terminal=false
StartupWMClass=rusty-cut-pro
DESKTOP

echo "Installed Rusty Cut Pro to: $PREFIX/bin/rusty-cut-pro"
echo "Run it with: $PREFIX/bin/rusty-cut-pro (or launch 'Rusty Cut Pro' from your app menu)"
EOF
chmod +x "$STAGE_DIR/install.sh"

tar -C "$OUT_DIR" -czf "$TAR_PATH" "$BUNDLE_NAME"
rm -rf "$STAGE_DIR"
echo "Built interactive Linux installer: $TAR_PATH"
