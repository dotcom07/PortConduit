#!/usr/bin/env bash
# Download and verify the open-source WineCX 26.3.0 (Wine 11.0) runtime into
# PortConduit's ignored local/runtime/ directory.
#
# Usage:
#   ./script/install_runtime.sh
#
# Environment overrides:
#   PORTCONDUIT_RUNTIME_VERSION  Release tag from dotcom07/PortCellar (default: v0.1.0-alpha.4)
#   PORTCONDUIT_RUNTIME_DIR      Destination parent directory (default: <repo>/local/runtime)
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUNTIME_REPO="dotcom07/PortCellar"
VERSION="${PORTCONDUIT_RUNTIME_VERSION:-v0.1.0-alpha.4}"
ASSET="cellar-wine-11.0-cx26.tar.xz"
RUNTIME_NAME="cellar-wine-11.0-cx26"
DEST_ROOT="${PORTCONDUIT_RUNTIME_DIR:-$REPO_ROOT/local/runtime}"
TARGET="$DEST_ROOT/$RUNTIME_NAME"

fail() { echo "error: $*" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || fail "PortConduit currently supports macOS only"

if [ -x "$TARGET/bin/wine" ]; then
  echo "Runtime already installed: $TARGET/bin/wine"
  exit 0
fi

BASE="https://github.com/${RUNTIME_REPO}/releases/download/${VERSION}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

fetch() {
  curl --fail --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
    --retry 2 --progress-bar --output "$2" "$1"
}

echo "Downloading SHA256SUMS.txt ($RUNTIME_REPO $VERSION)..."
fetch "$BASE/SHA256SUMS.txt" "$WORK/SHA256SUMS.txt"

expected="$(awk -v f="$ASSET" '$2 == f || $2 == "*" f { print $1 }' "$WORK/SHA256SUMS.txt")"
[ -n "$expected" ] || fail "$ASSET is not listed in SHA256SUMS.txt"

echo "Downloading $ASSET..."
fetch "$BASE/$ASSET" "$WORK/$ASSET"

actual="$(shasum -a 256 "$WORK/$ASSET" | awk '{ print $1 }')"
[ "$expected" = "$actual" ] || fail "checksum mismatch for $ASSET (expected $expected, got $actual)"
echo "Checksum verified ($actual)"

mkdir -p "$DEST_ROOT" "$WORK/extract"
tar -xJf "$WORK/$ASSET" -C "$WORK/extract"

if [ -x "$WORK/extract/$RUNTIME_NAME/bin/wine" ]; then
  SRC_DIR="$WORK/extract/$RUNTIME_NAME"
elif [ -x "$WORK/extract/bin/wine" ]; then
  SRC_DIR="$WORK/extract"
else
  fail "bin/wine not found inside $ASSET"
fi

rm -rf "$TARGET"
mv "$SRC_DIR" "$TARGET"

if [ "$(uname -m)" = "arm64" ] && ! arch -x86_64 /usr/bin/true 2>/dev/null; then
  echo "note: Apple Silicon Macs require Rosetta 2: softwareupdate --install-rosetta"
fi

echo "Installed runtime: $TARGET/bin/wine"
