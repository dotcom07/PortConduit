#!/usr/bin/env bash
# Install PortConduit.app from a GitHub Release (zero Rust/Homebrew required).
#
#   curl -fsSL https://raw.githubusercontent.com/dotcom07/PortConduit/main/script/install.sh | bash
#
# Environment:
#   PORTCONDUIT_VERSION      release tag or "latest" (default: v0.1.0-alpha.2)
#   PORTCONDUIT_INSTALL_DIR  destination folder (default: /Applications, or
#                            ~/Applications when /Applications is not writable)
#
# The archive is verified against the release's SHA256SUMS.txt, bundle ID, and
# code signature before replacing any existing copy.
set -euo pipefail

REPO="dotcom07/PortConduit"
VERSION="${PORTCONDUIT_VERSION:-v0.1.0-alpha.2}"
APP="PortConduit.app"
BUNDLE_ID="org.portconduit.PortConduit"

fail() { echo "error: $*" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || fail "PortConduit currently runs on macOS only"

if [ "$VERSION" = "latest" ]; then
  VERSION="$(curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
    -H 'Accept: application/vnd.github+json' \
    "https://api.github.com/repos/${REPO}/releases?per_page=10" \
    | /usr/bin/python3 -c 'import json,sys; rels=[r for r in json.load(sys.stdin) if not r.get("draft") and r.get("tag_name","").startswith("v")]; print(rels[0]["tag_name"] if rels else "")')"
  [ -n "$VERSION" ] || fail "could not resolve latest release tag from GitHub"
fi
case "$VERSION" in
  v[0-9]*) ;;
  *) fail "PORTCONDUIT_VERSION must be a release tag such as v0.1.0-alpha.2 or 'latest'" ;;
esac

if [ -n "${PORTCONDUIT_INSTALL_DIR:-}" ]; then
  DEST="$PORTCONDUIT_INSTALL_DIR"
elif [ -w /Applications ]; then
  DEST="/Applications"
else
  DEST="$HOME/Applications"
fi
mkdir -p "$DEST"

ASSET="PortConduit-${VERSION}-macos-arm64.zip"
BASE="https://github.com/${REPO}/releases/download/${VERSION}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

fetch() {
  curl --fail --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
    --retry 2 --progress-bar --output "$2" "$1"
}

echo "Downloading $ASSET ($VERSION)..."
fetch "$BASE/SHA256SUMS.txt" "$WORK/SHA256SUMS.txt"
fetch "$BASE/$ASSET" "$WORK/$ASSET"

expected="$(awk -v f="$ASSET" '$2 == f || $2 == "*" f { print $1 }' "$WORK/SHA256SUMS.txt")"
[ -n "$expected" ] || fail "$ASSET is not listed in SHA256SUMS.txt"
actual="$(shasum -a 256 "$WORK/$ASSET" | awk '{ print $1 }')"
[ "$expected" = "$actual" ] || fail "checksum mismatch for $ASSET"
echo "Checksum verified ($actual)"

ditto -x -k "$WORK/$ASSET" "$WORK/unpacked"
NEW="$WORK/unpacked/$APP"
[ -d "$NEW" ] || fail "$APP not found in $ASSET"
[ "$(defaults read "$NEW/Contents/Info" CFBundleIdentifier 2>/dev/null)" = "$BUNDLE_ID" ] \
  || fail "unexpected bundle identifier in $ASSET"
codesign --verify --deep --strict "$NEW" || fail "$APP failed code signature verification"

if [ "$(uname -m)" = "arm64" ] && ! arch -x86_64 /usr/bin/true 2>/dev/null; then
  echo "note: Rosetta 2 is required on Apple Silicon. Install it with: softwareupdate --install-rosetta --agree-to-license"
fi

TARGET="$DEST/$APP"
if [ -e "$TARGET" ]; then
  [ "$(defaults read "$TARGET/Contents/Info" CFBundleIdentifier 2>/dev/null)" = "$BUNDLE_ID" ] \
    || fail "$TARGET exists and is not PortConduit; move it away first"
  pgrep -f "$TARGET/Contents/MacOS/" >/dev/null && fail "quit PortConduit before updating it"
  mv "$TARGET" "$WORK/previous.app"
fi
if ! ditto "$NEW" "$TARGET" || ! codesign --verify --deep --strict "$TARGET"; then
  rm -rf "$TARGET"
  [ -d "$WORK/previous.app" ] && mv "$WORK/previous.app" "$TARGET"
  fail "could not copy $APP to $DEST"
fi

# Optionally expose `portconduit` CLI under ~/.local/bin if writable
mkdir -p "$HOME/.local/bin"
ln -sf "$TARGET/Contents/Helpers/portconduit" "$HOME/.local/bin/portconduit" || true

echo "Installed $TARGET ($VERSION)"
echo "Open it with: open \"$TARGET\""
