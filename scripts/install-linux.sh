#!/usr/bin/env bash
set -euo pipefail

# Rusty Cut Pro — Automatic Cross-Distro / Cross-Arch Linux Installer
# Detects CPU architecture (x86_64 / arm64 / armv7 / i686) and Linux distro family
# (Arch/CachyOS, Debian/Ubuntu, Fedora/RHEL, openSUSE, or generic Linux).
# Supports default OS drive installation OR any custom folder (external SSD/HDD).

VERSION="${RCP_VERSION:-1.0.0}"
REPO="${RCP_GITHUB_REPO:-KingKimori/RustyCutPro}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "========================================================"
echo "  Rusty Cut Pro v${VERSION} — Automatic Linux Installer"
echo "========================================================"

# 1. Detect CPU architecture
RAW_ARCH="$(uname -m)"
case "$RAW_ARCH" in
  x86_64|amd64)   ARCH_LABEL="x86_64";      ARCH_HUMAN="x86_64 (64-bit Intel/AMD)" ;;
  aarch64|arm64)  ARCH_LABEL="arm64";       ARCH_HUMAN="ARM64 (64-bit ARM)" ;;
  armv7l|armv7)   ARCH_LABEL="armv7-32bit"; ARCH_HUMAN="ARMv7 (32-bit ARM)" ;;
  i686|i386)      ARCH_LABEL="x86-32bit";   ARCH_HUMAN="x86 (32-bit Intel/AMD)" ;;
  *)
    echo "Unsupported CPU architecture: $RAW_ARCH"
    exit 1
    ;;
esac

# 2. Detect Linux distribution family
DISTRO_NAME="Linux"
DISTRO_FAMILY="generic"
if [ -r /etc/os-release ]; then
  # shellcheck disable=SC1091
  . /etc/os-release
  DISTRO_NAME="${PRETTY_NAME:-${NAME:-Linux}}"
  ID_COMBINED="$(echo "${ID:-} ${ID_LIKE:-}" | tr '[:upper:]' '[:lower:]')"
  case "$ID_COMBINED" in
    *cachyos*|*arch*|*manjaro*|*endeavouros*|*garuda*|*steamos*)
      DISTRO_FAMILY="arch"
      ;;
    *debian*|*ubuntu*|*linuxmint*|*pop*|*zorin*|*elementary*|*kali*)
      DISTRO_FAMILY="debian"
      ;;
    *fedora*|*rhel*|*centos*|*rocky*|*alma*|*nobara*)
      DISTRO_FAMILY="fedora"
      ;;
    *suse*|*opensuse*)
      DISTRO_FAMILY="suse"
      ;;
    *)
      DISTRO_FAMILY="generic"
      ;;
  esac
fi

echo "Detected CPU:    $ARCH_HUMAN"
echo "Detected Distro: $DISTRO_NAME (family: $DISTRO_FAMILY)"
echo ""

# 3. Parse optional CLI flags or prompt interactively for install location
PREFIX=""
AUTO_YES=0
for arg in "$@"; do
  case "$arg" in
    --prefix=*) PREFIX="${arg#*=}" ;;
    --yes|-y)   AUTO_YES=1 ;;
  esac
done

DEFAULT_PREFIX="$HOME/.local"
if [ -z "$PREFIX" ]; then
  if [ "$AUTO_YES" -eq 1 ]; then
    PREFIX="$DEFAULT_PREFIX"
  else
    echo "Where would you like to install Rusty Cut Pro?"
    echo "  1) Default OS drive ($DEFAULT_PREFIX) [recommended]"
    echo "  2) Custom folder (e.g. an external SSD or secondary drive)"
    read -r -p "Choose [1/2] (default 1): " CHOICE
    CHOICE="${CHOICE:-1}"
    if [ "$CHOICE" = "2" ]; then
      read -r -p "Enter full install path (e.g. /mnt/ssd/RustyCutPro): " CUSTOM_PATH
      if [ -z "$CUSTOM_PATH" ]; then
        echo "No path entered; using default: $DEFAULT_PREFIX"
        PREFIX="$DEFAULT_PREFIX"
      else
        PREFIX="$CUSTOM_PATH"
      fi
    else
      PREFIX="$DEFAULT_PREFIX"
    fi
  fi
fi

# 4. Install helpful runtime dependency check notice (ffmpeg)
if ! command -v ffmpeg >/dev/null 2>&1; then
  echo ""
  echo "Note: 'ffmpeg' is recommended for full video decode/export."
  case "$DISTRO_FAMILY" in
    arch)   echo "  Install hint (Arch/CachyOS): sudo pacman -S ffmpeg" ;;
    debian) echo "  Install hint (Debian/Ubuntu): sudo apt install ffmpeg" ;;
    fedora) echo "  Install hint (Fedora): sudo dnf install ffmpeg" ;;
    suse)   echo "  Install hint (openSUSE): sudo zypper install ffmpeg" ;;
  esac
fi

# 5. Locate local tarball/deb or download from GitHub Releases
TAR_NAME="RustyCutPro-${VERSION}-Linux-${ARCH_LABEL}.tar.gz"
DEB_NAME="rusty-cut-pro_${VERSION}_${ARCH_LABEL}.deb"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

# Prefer .deb on Debian/Ubuntu only when installing to default OS drive
if [ "$DISTRO_FAMILY" = "debian" ] && [ "$PREFIX" = "$DEFAULT_PREFIX" ] && [ -f "$HERE/$DEB_NAME" ]; then
  echo "Installing native .deb package for $DISTRO_NAME ($ARCH_LABEL)..."
  sudo dpkg -i "$HERE/$DEB_NAME" || sudo apt-get install -f -y
  echo "Done! Launch 'Rusty Cut Pro' from your app menu."
  exit 0
fi

TAR_PATH=""
if [ -f "$HERE/$TAR_NAME" ]; then
  TAR_PATH="$HERE/$TAR_NAME"
else
  URL="https://github.com/${REPO}/releases/latest/download/${TAR_NAME}"
  echo ""
  echo "Downloading $TAR_NAME..."
  if command -v curl >/dev/null 2>&1; then
    curl -fL "$URL" -o "$WORK_DIR/$TAR_NAME"
  elif command -v wget >/dev/null 2>&1; then
    wget -O "$WORK_DIR/$TAR_NAME" "$URL"
  else
    echo "Error: neither curl nor wget is installed. Please install one and retry."
    exit 1
  fi
  TAR_PATH="$WORK_DIR/$TAR_NAME"
fi

# 6. Extract and install binary, multi-size icons, and .desktop entry
echo "Extracting to $PREFIX..."
tar -xzf "$TAR_PATH" -C "$WORK_DIR"
BUNDLE_DIR="$(find "$WORK_DIR" -maxdepth 1 -type d -name "RustyCutPro-*" | head -n 1)"
if [ -z "$BUNDLE_DIR" ] || [ ! -f "$BUNDLE_DIR/bin/rusty-cut-pro" ]; then
  echo "Error: invalid archive layout in $TAR_NAME"
  exit 1
fi

mkdir -p "$PREFIX/bin"
cp "$BUNDLE_DIR/bin/rusty-cut-pro" "$PREFIX/bin/rusty-cut-pro"
chmod 755 "$PREFIX/bin/rusty-cut-pro"

ICON_BASE="$HOME/.local/share/icons/hicolor"
mkdir -p "$ICON_BASE/256x256/apps" "$ICON_BASE/512x512/apps" "$HOME/.local/share/pixmaps" "$HOME/.local/share/applications"
cp "$BUNDLE_DIR/icons/rusty-cut-pro-256.png" "$ICON_BASE/256x256/apps/rusty-cut-pro.png"
cp "$BUNDLE_DIR/icons/rusty-cut-pro-512.png" "$ICON_BASE/512x512/apps/rusty-cut-pro.png"
cp "$BUNDLE_DIR/icons/rusty-cut-pro-256.png" "$HOME/.local/share/pixmaps/rusty-cut-pro.png"

# Also update desktop icon cache if available so dock & task manager immediately show the icon
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$ICON_BASE" >/dev/null 2>&1 || true
fi

cat > "$HOME/.local/share/applications/rusty-cut-pro.desktop" << DESKTOP
[Desktop Entry]
Name=Rusty Cut Pro
GenericName=Video Editor
Comment=Cross-platform Magnetic Timeline video editor built in Rust
Exec=$PREFIX/bin/rusty-cut-pro %U
Icon=rusty-cut-pro
Type=Application
Categories=AudioVideo;Video;AudioVideoEditing;
Terminal=false
StartupWMClass=rusty-cut-pro
DESKTOP

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi

echo ""
echo "Installed Rusty Cut Pro successfully!"
echo "  Binary: $PREFIX/bin/rusty-cut-pro"
echo "  Menu:   Rusty Cut Pro (with dock & task manager icon)"
