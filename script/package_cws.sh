#!/usr/bin/env bash
# Validate and package PortConduit Bridge (`extension/`) for Chrome Web Store upload.
# Output: local/dist/PortConduit-Bridge-cws-<version>.zip (manifest.json at ZIP root).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EXT_DIR="$REPO_ROOT/extension"
OUT_DIR="${1:-$REPO_ROOT/local/dist}"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

echo "==> [1/3] Validating extension/manifest.json and icons..."
VERSION="$(python3 - "$EXT_DIR" <<'PY'
import json, os, struct, sys

ext_dir = sys.argv[1]
manifest_path = os.path.join(ext_dir, "manifest.json")
with open(manifest_path, "r", encoding="utf-8") as f:
    m = json.load(f)

name = m.get("name", "")
desc = m.get("description", "")
version = m.get("version", "")
if not name or len(name) > 45:
    sys.exit(f"error: manifest name must be 1..45 chars (got {len(name)})")
if not desc or len(desc) > 132:
    sys.exit(f"error: manifest description must be 1..132 chars (got {len(desc)})")
if not version:
    sys.exit("error: manifest version is missing")

icons = m.get("icons", {})
for req in ("16", "48", "128"):
    if req not in icons:
        sys.exit(f"error: manifest icons missing required size {req}")

for size_str, rel in icons.items():
    p = os.path.join(ext_dir, rel)
    if not os.path.isfile(p):
        sys.exit(f"error: icon file missing: {rel}")
    with open(p, "rb") as img:
        hdr = img.read(24)
    if hdr[:8] != b"\x89PNG\r\n\x1a\n":
        sys.exit(f"error: {rel} is not a valid PNG")
    w, h = struct.unpack(">II", hdr[16:24])
    expected = int(size_str)
    if w != expected or h != expected:
        sys.exit(f"error: {rel} is {w}x{h}, expected {expected}x{expected}")

print(version)
PY
)"

echo "==> [2/3] Checking extension JS syntax..."
for f in "$EXT_DIR"/*.js; do
  node --check "$f"
done

ZIP_PATH="$OUT_DIR/PortConduit-Bridge-cws-${VERSION}.zip"
rm -f "$ZIP_PATH"

echo "==> [3/3] Creating Chrome Web Store upload archive ($ZIP_PATH)..."
(
  cd "$EXT_DIR"
  zip -q -r "$ZIP_PATH" \
    manifest.json \
    background.js \
    content_main.js \
    content_isolated.js \
    popup.html \
    popup.js \
    icons \
    -x '*.DS_Store' '__MACOSX/*'
)

unzip -l "$ZIP_PATH"
echo "Ready for Chrome Web Store upload: $ZIP_PATH"
