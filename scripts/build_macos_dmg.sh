#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
APP_NAME="Rusty Cut Pro.app"
APP_DIR="$PROJECT_DIR/$APP_NAME"
ARCH_NAME="${1:-universal}"
OUT_DIR="$PROJECT_DIR/installers/macos"
if [ "$ARCH_NAME" = "universal" ]; then
  DMG_LABEL="Universal"
else
  DMG_LABEL="$ARCH_NAME"
fi
DMG_PATH="$OUT_DIR/RustyCutPro-1.0.0-macOS-${DMG_LABEL}.dmg"
RW_DMG="$(mktemp -u /tmp/rcp_dmg_XXXXXX).dmg"
STAGING_DIR="$(mktemp -d)"
MOUNT_DIR=""

cleanup() {
  if [ -n "$MOUNT_DIR" ] && [ -d "$MOUNT_DIR" ]; then
    hdiutil detach "$MOUNT_DIR" -quiet 2>/dev/null || hdiutil detach "$MOUNT_DIR" -force -quiet 2>/dev/null || true
  fi
  rm -f "$RW_DMG"
  rm -rf "$STAGING_DIR"
}
trap cleanup EXIT

bash "$SCRIPT_DIR/build_macos_app.sh" "$ARCH_NAME"

mkdir -p "$OUT_DIR" "$STAGING_DIR/.background"
rm -f "$DMG_PATH"

cp -R "$APP_DIR" "$STAGING_DIR/$APP_NAME"
ln -s /Applications "$STAGING_DIR/Applications"
if [ -f "$PROJECT_DIR/assets/dmg-background.png" ]; then
  cp "$PROJECT_DIR/assets/dmg-background.png" "$STAGING_DIR/.background/background.png"
fi

echo "Creating read-write DMG staging image..."
hdiutil create \
  -volname "Rusty Cut Pro" \
  -srcfolder "$STAGING_DIR" \
  -ov \
  -format UDRW \
  "$RW_DMG"

# Arrange icons like Rectangle (App left, arrow center, Applications right)
if MOUNT_INFO="$(hdiutil attach -readwrite -noverify -noautoopen "$RW_DMG" 2>/dev/null)"; then
  MOUNT_DIR="$(echo "$MOUNT_INFO" | awk '/\/Volumes\// {for (i=3; i<=NF; i++) printf "%s ", $i; print ""}' | sed 's/ *$//')"
  if [ -n "$MOUNT_DIR" ] && command -v osascript >/dev/null 2>&1; then
    VOL_NAME="$(basename "$MOUNT_DIR")"
    osascript << APPLESCRIPT || true
tell application "Finder"
  tell disk "$VOL_NAME"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {240, 180, 900, 580}
    set viewOptions to the icon view options of container window
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to 112
    set background picture of viewOptions to file ".background:background.png"
    set position of item "$APP_NAME" of container window to {165, 190}
    set position of item "Applications" of container window to {495, 190}
    close
    open
    update without registering applications
    delay 1
  end tell
end tell
APPLESCRIPT
    sync
  fi
  hdiutil detach "$MOUNT_DIR" -quiet || hdiutil detach "$MOUNT_DIR" -force -quiet || true
  MOUNT_DIR=""
fi

echo "Compressing final drag-to-Applications DMG at $DMG_PATH..."
hdiutil convert "$RW_DMG" -format UDZO -imagekey zlib-level=9 -o "$DMG_PATH"

echo "Verifying DMG..."
hdiutil verify "$DMG_PATH"
echo "Done: $DMG_PATH"
