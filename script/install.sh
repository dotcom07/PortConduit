#!/usr/bin/env bash
# One-step macOS setup for PortConduit (zero Homebrew / zero 7zz required).
#
# What this script does:
#   1. Checks macOS + Rosetta 2 on Apple Silicon
#   2. Builds the native Rust `portconduit` binary (no Python / 7zz runtime deps)
#   3. Downloads & SHA-256 verifies the open-source WineCX 26.3.0 runtime
#   4. Sets up the DigitalZone ICT_REPORTX Wine prefix (pure Rust NSIS & CAB extraction)
#   5. Optionally registers Chrome Native Messaging if PORTCONDUIT_EXTENSION_ID is set
#
# Usage:
#   ./script/install.sh [path/to/ICT_REPORTX_SETUP.exe]
#   PORTCONDUIT_EXTENSION_ID=<32-char-id> ./script/install.sh
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LOCAL_BIN_DIR="$REPO_ROOT/local/bin"
BIN="$LOCAL_BIN_DIR/portconduit"

fail() { echo "error: $*" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || fail "PortConduit currently supports macOS only."

# 1. Check Rosetta 2 on Apple Silicon
if [ "$(uname -m)" = "arm64" ] && ! arch -x86_64 /usr/bin/true 2>/dev/null; then
  echo "Rosetta 2 is required on Apple Silicon Macs."
  echo "Install it now with: softwareupdate --install-rosetta --agree-to-license"
  exit 1
fi

# 2. Build native Rust binary
if ! command -v cargo >/dev/null 2>&1; then
  fail "Rust toolchain (cargo) is required to build from source. Install via https://rustup.rs"
fi

echo "==> [1/4] Building native portconduit binary (release)..."
cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"
mkdir -p "$LOCAL_BIN_DIR"
cp "$REPO_ROOT/target/release/portconduit" "$BIN"
chmod +x "$BIN"

# 3. Install verified open-source WineCX runtime
echo "==> [2/4] Ensuring WineCX runtime..."
"$BIN" runtime install

# Check optional Ghostscript PDF engine (required on macOS 14+ for PDF Auto-Save & CUPS)
if ! "$BIN" runtime status --json | grep -q '"gs_installed": true'; then
  echo "    Note: Ghostscript (gs) is not installed yet (needed for PDF Auto-Save & CUPS)."
  echo "    Install it via: $BIN runtime install-pdf"
  echo "    Or download the standalone macOS .pkg (no Terminal) from https://pages.uoregon.edu/koch/"
fi

# 4. Optional module setup if user already downloaded ICT_REPORTX_SETUP.exe
if [ $# -ge 1 ]; then
  echo "==> [3/4] Setting up DigitalZone ICT_REPORTX from user-provided installer..."
  "$BIN" setup digitalzone-reportx "$1"
else
  echo "==> [3/4] Skipping vendor EXE setup (PortConduit never bundles or downloads vendor installers)."
  echo "    1. Open your certificate portal and download ICT_REPORTX_SETUP.exe to ~/Downloads/"
  echo "    2. Then run:"
  echo "       $BIN setup digitalzone-reportx ~/Downloads/ICT_REPORTX_SETUP.exe"
fi

# 5. Optional Chrome Native Messaging registration
if [ -n "${PORTCONDUIT_EXTENSION_ID:-}" ]; then
  echo "==> [4/4] Registering Chrome Native Messaging host..."
  "$BIN" native-host install --extension-id "$PORTCONDUIT_EXTENSION_ID" --binary "$BIN"
else
  echo "==> [4/4] Chrome Native Messaging (optional zero-server mode):"
  echo "    1. Load $REPO_ROOT/extension in chrome://extensions (Developer mode -> Load unpacked)"
  echo "    2. Run:"
  echo "       $BIN native-host install --extension-id <YOUR_EXTENSION_ID>"
  echo "    Or run the HTTP fallback server:"
  echo "       $BIN serve"
fi
