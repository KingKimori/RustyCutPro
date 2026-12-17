#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
APP_NAME="Rusty Cut Pro.app"
APP_DIR="$PROJECT_DIR/$APP_NAME"
ARCH_MODE="${1:-$(uname -m)}"

cd "$PROJECT_DIR"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS"
mkdir -p "$APP_DIR/Contents/Resources"

if [ "$ARCH_MODE" = "universal" ]; then
  echo "Building Universal macOS binary (arm64 + x86_64)..."
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  lipo -create \
    "$PROJECT_DIR/target/aarch64-apple-darwin/release/rusty-cut-pro" \
    "$PROJECT_DIR/target/x86_64-apple-darwin/release/rusty-cut-pro" \
    -output "$APP_DIR/Contents/MacOS/rusty-cut-pro"
elif [ "$ARCH_MODE" = "arm64" ] || [ "$ARCH_MODE" = "aarch64" ]; then
  echo "Building Rusty Cut Pro for macOS (arm64)..."
  cargo build --release --target aarch64-apple-darwin
  cp "$PROJECT_DIR/target/aarch64-apple-darwin/release/rusty-cut-pro" "$APP_DIR/Contents/MacOS/rusty-cut-pro"
elif [ "$ARCH_MODE" = "x86_64" ] || [ "$ARCH_MODE" = "intel" ]; then
  echo "Building Rusty Cut Pro for macOS (x86_64)..."
  cargo build --release --target x86_64-apple-darwin
  cp "$PROJECT_DIR/target/x86_64-apple-darwin/release/rusty-cut-pro" "$APP_DIR/Contents/MacOS/rusty-cut-pro"
else
  echo "Building Rusty Cut Pro for macOS ($(uname -m))..."
  cargo build --release
  cp "$PROJECT_DIR/target/release/rusty-cut-pro" "$APP_DIR/Contents/MacOS/rusty-cut-pro"
fi

chmod +x "$APP_DIR/Contents/MacOS/rusty-cut-pro"
cp "$PROJECT_DIR/assets/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"

cat > "$APP_DIR/Contents/Info.plist" << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>rusty-cut-pro</string>
    <key>CFBundleIdentifier</key>
    <string>com.private.rustycutpro</string>
    <key>CFBundleName</key>
    <string>Rusty Cut Pro</string>
    <key>CFBundleDisplayName</key>
    <string>Rusty Cut Pro</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleVersion</key>
    <string>1.0.0</string>
    <key>CFBundleShortVersionString</key>
    <string>1.0.0</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

cat > "$APP_DIR/Contents/PkgInfo" << 'EOF'
APPL????
EOF

touch "$APP_DIR"
xattr -cr "$APP_DIR" 2>/dev/null || true
codesign --force --deep --sign - "$APP_DIR" 2>/dev/null || true
echo "Built: $APP_DIR"
