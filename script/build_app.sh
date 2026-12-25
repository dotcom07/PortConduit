#!/usr/bin/env bash
# Build the Rust `portconduit` CLI and the SwiftUI `PortConduit.app` bundle.
# Output: local/dist/PortConduit.app (gitignored).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_SRC="$REPO_ROOT/apps/PortConduit"
DIST_DIR="$REPO_ROOT/local/dist"
APP_BUNDLE="$DIST_DIR/PortConduit.app"

APP_VERSION="${PORTCONDUIT_APP_VERSION:-0.1.0-alpha.8}"

echo "==> [1/3] Building Rust CLI (portconduit ${APP_VERSION})..."
PORTCONDUIT_BUILD_VERSION="$APP_VERSION" cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"
mkdir -p "$REPO_ROOT/local/bin"
cp "$REPO_ROOT/target/release/portconduit" "$REPO_ROOT/local/bin/portconduit"
chmod +x "$REPO_ROOT/local/bin/portconduit"

echo "==> [2/3] Building SwiftUI macOS app..."
swift build -c release --package-path "$APP_SRC"
SWIFT_BIN="$(swift build -c release --package-path "$APP_SRC" --show-bin-path)/PortConduit"

echo "==> [3/3] Assembling $APP_BUNDLE..."
rm -rf "$APP_BUNDLE"
mkdir -p \
  "$APP_BUNDLE/Contents/MacOS" \
  "$APP_BUNDLE/Contents/Helpers" \
  "$APP_BUNDLE/Contents/Resources"

cp "$SWIFT_BIN" "$APP_BUNDLE/Contents/MacOS/PortConduit"
cp "$REPO_ROOT/target/release/portconduit" "$APP_BUNDLE/Contents/Helpers/portconduit"

# Assemble a tiny LSBackgroundOnly + LSFileQuarantineEnabled=false helper bundle so
# Chrome Native Messaging can hand off Wine launches via macOS LaunchServices without
# inheriting Chrome's process-level file quarantine flag onto Wine/wineserver tmpmap files.
RUNNER_BUNDLE="$APP_BUNDLE/Contents/Helpers/PortConduitRunner.app"
mkdir -p "$RUNNER_BUNDLE/Contents/MacOS"
cp "$REPO_ROOT/target/release/portconduit" "$RUNNER_BUNDLE/Contents/MacOS/PortConduitRunner"
chmod +x "$RUNNER_BUNDLE/Contents/MacOS/PortConduitRunner"
cat > "$RUNNER_BUNDLE/Contents/Info.plist" <<RUNNER_PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>PortConduitRunner</string>
    <key>CFBundleIdentifier</key>
    <string>org.portconduit.PortConduitRunner</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>PortConduitRunner</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${APP_VERSION}</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSBackgroundOnly</key>
    <true/>
    <key>LSFileQuarantineEnabled</key>
    <false/>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
</dict>
</plist>
RUNNER_PLIST

cp "$APP_SRC/Resources/PortConduit.icns" "$APP_BUNDLE/Contents/Resources/PortConduit.icns"
cp -R "$REPO_ROOT/extension" "$APP_BUNDLE/Contents/Resources/extension"
for manifest in "$REPO_ROOT"/modules/*/module.toml; do
  [ -f "$manifest" ] || continue
  mod_name="$(basename "$(dirname "$manifest")")"
  mkdir -p "$APP_BUNDLE/Contents/Resources/modules/$mod_name"
  cp "$manifest" "$APP_BUNDLE/Contents/Resources/modules/$mod_name/module.toml"
done

cat > "$APP_BUNDLE/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleLocalizations</key>
    <array>
        <string>en</string>
        <string>ko</string>
    </array>
    <key>CFBundleExecutable</key>
    <string>PortConduit</string>
    <key>CFBundleIconFile</key>
    <string>PortConduit.icns</string>
    <key>CFBundleIdentifier</key>
    <string>org.portconduit.PortConduit</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>PortConduit</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${APP_VERSION}</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSFileQuarantineEnabled</key>
    <false/>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

codesign --force --sign - "$RUNNER_BUNDLE" >/dev/null 2>&1 || true
codesign --force --deep --sign - "$APP_BUNDLE" >/dev/null 2>&1 || true
echo "Built: $APP_BUNDLE"
echo "Open with: open \"$APP_BUNDLE\""
