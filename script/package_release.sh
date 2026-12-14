#!/usr/bin/env bash
# Package PortConduit.app and the MV3 browser extension for a GitHub Release.
# Usage: ./script/package_release.sh <tag> [output-dir]
# Example: ./script/package_release.sh v0.1.0-alpha.1 local/release
set -euo pipefail

TAG="${1:?Usage: $0 <tag> [output-dir]}"
case "$TAG" in
  v[0-9]*) ;;
  *) echo "error: tag must start with v<major> (got: $TAG)" >&2; exit 1 ;;
esac

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="${2:-$REPO_ROOT/local/release}"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

echo "==> Building PortConduit.app ($TAG)..."
PORTCONDUIT_APP_VERSION="${TAG#v}" "$REPO_ROOT/script/build_app.sh"

APP_BUNDLE="$REPO_ROOT/local/dist/PortConduit.app"
codesign --verify --deep --strict "$APP_BUNDLE"

APP_ZIP="$OUT_DIR/PortConduit-${TAG}-macos-arm64.zip"
EXT_ZIP="$OUT_DIR/PortConduit-${TAG}-extension.zip"
rm -f "$APP_ZIP" "$EXT_ZIP" "$OUT_DIR/SHA256SUMS.txt"

echo "==> Packaging $APP_ZIP..."
ditto -c -k --sequesterRsrc --keepParent "$APP_BUNDLE" "$APP_ZIP"

echo "==> Packaging $EXT_ZIP..."
ditto -c -k --sequesterRsrc --keepParent "$REPO_ROOT/extension" "$EXT_ZIP"

echo "==> Writing and verifying SHA256SUMS.txt..."
(
  cd "$OUT_DIR"
  shasum -a 256 \
    "PortConduit-${TAG}-macos-arm64.zip" \
    "PortConduit-${TAG}-extension.zip" > SHA256SUMS.txt
  shasum -a 256 -c SHA256SUMS.txt
)

echo "Packaged release assets in $OUT_DIR:"
ls -lh "$OUT_DIR"
