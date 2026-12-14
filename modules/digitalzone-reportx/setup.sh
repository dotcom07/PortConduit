#!/usr/bin/env bash
set -euo pipefail

# Reproducible macOS Wine prefix setup for DigitalZone ICT_REPORTX
# Usage:
#   ./setup.sh [path/to/ICT_REPORTX_SETUP.exe]
#
# Environment overrides:
#   PORTCONDUIT_WINE_BIN / REPORTX_WINE_BIN  Path to wine binary (recommended: WineCX 26 build;
#                                            stock Homebrew wine-stable 11.0 hits an imm32/WoW64 crash)
#   PORTCONDUIT_STATE_DIR                    State directory (default: ./.state)
#   REPORTX_WINEPREFIX                       Target Wine prefix (default: <state_dir>/wine_prefix)
#   REPORTX_SETUP_URL                        Download URL for ICT_REPORTX_SETUP.exe
#   REPORTX_VC6_URL                          Download URL for Microsoft VC6 Redistributable (mfc42.dll)

MODULE_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$MODULE_DIR/../.." && pwd)"
STATE_DIR="${PORTCONDUIT_STATE_DIR:-$MODULE_DIR/.state}"
WINE_PREFIX="${REPORTX_WINEPREFIX:-$STATE_DIR/wine_prefix}"
DEPS_DIR="$STATE_DIR/deps"
IMG_EXTRACT_DIR="$STATE_DIR/extracted_imagesafer"

VC6_URL="${REPORTX_VC6_URL:-https://download.microsoft.com/download/vc60pro/Update/2/W9XNT4/EN-US/VC6RedistSetup_deu.exe}"

# Detect 7-Zip
SEVENZ=""
for cmd in 7zz 7z; do
  if command -v "$cmd" >/dev/null 2>&1; then
    SEVENZ="$(command -v "$cmd")"
    break
  fi
done
if [ -z "$SEVENZ" ]; then
  echo "ERROR: 7zz (or 7z) is required. Install via: brew install sevenzip" >&2
  exit 1
fi

# Detect Wine binary via shared Python detector in reportx_bridge.py
WINE_BIN="${PORTCONDUIT_WINE_BIN:-${REPORTX_WINE_BIN:-}}"
if [ -z "$WINE_BIN" ]; then
  WINE_BIN="$(python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import reportx_bridge as b; print(b.detect_wine_bin())' "$MODULE_DIR")"
fi
if [ -z "$WINE_BIN" ] || [ ! -x "$WINE_BIN" ]; then
  echo "ERROR: No executable Wine binary found. Set PORTCONDUIT_WINE_BIN=/path/to/wine" >&2
  exit 1
fi
WINE_DIR="$(dirname "$WINE_BIN")"
WINESERVER_BIN="$WINE_DIR/wineserver"

# Locate user-downloaded ICT_REPORTX_SETUP.exe (never auto-downloaded from vendor)
SETUP_EXE="${1:-}"
if [ -z "$SETUP_EXE" ]; then
  if [ -f "$REPO_ROOT/local/ICT_REPORTX_SETUP.exe" ]; then
    SETUP_EXE="$REPO_ROOT/local/ICT_REPORTX_SETUP.exe"
  elif [ -f "$HOME/Downloads/ICT_REPORTX_SETUP.exe" ]; then
    SETUP_EXE="$HOME/Downloads/ICT_REPORTX_SETUP.exe"
  else
    echo "ERROR: ICT_REPORTX_SETUP.exe not found." >&2
    echo "Download ICT_REPORTX_SETUP.exe from your certificate portal first, then run:" >&2
    echo "  $0 ~/Downloads/ICT_REPORTX_SETUP.exe" >&2
    exit 1
  fi
fi
if [ ! -f "$SETUP_EXE" ]; then
  echo "ERROR: Installer not found: $SETUP_EXE" >&2
  exit 1
fi

echo "==> Using WINE_BIN:    $WINE_BIN"
echo "==> Using WINEPREFIX:  $WINE_PREFIX"
echo "==> Using SETUP_EXE:   $SETUP_EXE"

export WINEPREFIX="$WINE_PREFIX"
export MVK_CONFIG_LOG_LEVEL=0
export WINEDEBUG=-all

mkdir -p "$STATE_DIR"

echo "[1/5] Initializing clean Wine prefix..."
"$WINESERVER_BIN" -k 2>/dev/null || true
rm -rf "$WINE_PREFIX"
mkdir -p "$WINE_PREFIX"
"$WINE_BIN" wineboot --init
"$WINESERVER_BIN" -w 2>/dev/null || true

echo "[2/5] Running ICT_REPORTX_SETUP.exe (/VERYSILENT)..."
mkdir -p "$WINE_PREFIX/drive_c/temp"
cp "$SETUP_EXE" "$WINE_PREFIX/drive_c/temp/ICT_REPORTX_SETUP.exe"
SETUP_LOG="$WINE_PREFIX/drive_c/temp/setup.log"

"$WINE_BIN" 'C:\temp\ICT_REPORTX_SETUP.exe' /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG='C:\temp\setup.log' >/dev/null 2>&1 &
SETUP_PID=$!

# Inno Setup finishes core REPORTX installation and then spawns ImageSaferInstaller.exe
# (MarkAny anti-capture driver installer), which can stall under Wine.
# Poll setup.log until the core install succeeds, then stop the Wine session cleanly.
INSTALLED=0
for _ in $(seq 1 45); do
  if [ -f "$SETUP_LOG" ] && grep -q "Installation process succeeded\." "$SETUP_LOG" 2>/dev/null; then
    INSTALLED=1
    break
  fi
  if ! kill -0 "$SETUP_PID" 2>/dev/null; then
    break
  fi
  sleep 1
done

kill "$SETUP_PID" 2>/dev/null || true
"$WINESERVER_BIN" -k 2>/dev/null || true

APP_DIR="$WINE_PREFIX/drive_c/ProgramData/DAMON/REPORTX"
if [ ! -f "$APP_DIR/REPORTX.exe" ] || [ ! -f "$APP_DIR/ImageSaferInstaller.exe" ]; then
  echo "ERROR: REPORTX.exe or ImageSaferInstaller.exe missing after setup." >&2
  [ -f "$SETUP_LOG" ] && tail -n 30 "$SETUP_LOG" >&2
  exit 1
fi
echo "    Core REPORTX installation succeeded (installed=$INSTALLED)."

echo "[3/5] Extracting WebSafer_Damon.OCX and companion DLLs from ImageSaferInstaller.exe..."
rm -rf "$IMG_EXTRACT_DIR"
mkdir -p "$IMG_EXTRACT_DIR"
"$SEVENZ" x -aou -o"$IMG_EXTRACT_DIR" "$APP_DIR/ImageSaferInstaller.exe" >/dev/null 2>&1 || true

SYS32="$WINE_PREFIX/drive_c/windows/syswow64"
[ -d "$SYS32" ] || SYS32="$WINE_PREFIX/drive_c/windows/system32"

python3 - "$IMG_EXTRACT_DIR" "$SYS32" <<'PY'
import glob, os, re, shutil, sys

extract_dir, sys32 = sys.argv[1], sys.argv[2]
sysdir = os.path.join(extract_dir, "$SYSDIR")
mapped = {}

for p in sorted(glob.glob(os.path.join(sysdir, "*"))):
    if not os.path.isfile(p):
        continue
    name = os.path.basename(p)
    if name.lower() == "macs.dll":
        mapped["MACS.dll"] = p
        continue
    data = open(p, "rb").read()
    u16 = [m.group(0).decode("utf-16le") for m in re.finditer(rb"(?:[\x20-\x7e]\x00){4,}", data)]
    joined = "\n".join(u16).lower()
    if "websafer_damon.ocx" in joined:
        mapped["WebSafer_Damon.OCX"] = p
    elif "macommapi.dll" in joined:
        mapped["MaCommAPI.DLL"] = p
    elif "msvcp60.dll" in joined:
        mapped["MSVCP60.DLL"] = p

required = ["WebSafer_Damon.OCX", "MaCommAPI.DLL", "MSVCP60.DLL", "MACS.dll"]
missing = [k for k in required if k not in mapped]
if missing:
    raise SystemExit(f"ERROR: Missing extracted ImageSafer files: {missing} (found: {list(mapped)})")

for dst_name, src_path in mapped.items():
    shutil.copy2(src_path, os.path.join(sys32, dst_name))
    print(f"    Copied {os.path.basename(src_path)} -> {dst_name}")
PY

echo "[4/5] Fetching official Microsoft VC6 redistributable for mfc42.dll..."
mkdir -p "$DEPS_DIR/vc6/inner"
VC6_EXE="$DEPS_DIR/VC6RedistSetup_deu.exe"
if [ ! -f "$VC6_EXE" ]; then
  curl -fL "$VC6_URL" -o "$VC6_EXE"
fi
if [ ! -f "$DEPS_DIR/vc6/inner/mfc42.dll" ]; then
  "$SEVENZ" x -y -o"$DEPS_DIR/vc6" "$VC6_EXE" >/dev/null
  "$SEVENZ" x -y -o"$DEPS_DIR/vc6/inner" "$DEPS_DIR/vc6/vcredist.exe" >/dev/null
fi
cp "$DEPS_DIR/vc6/inner/mfc42.dll" "$SYS32/MFC42.DLL"
cp "$DEPS_DIR/vc6/inner/mfc42.dll" "$SYS32/mfc42.dll"

echo "[5/5] Registering WebSafer_Damon.OCX ({C255D909-D01A-4E81-95F7-E47C03A9EDF9})..."
"$WINE_BIN" 'C:\windows\syswow64\regsvr32.exe' /s 'C:\windows\syswow64\WebSafer_Damon.OCX' >/dev/null 2>&1 &
REG_PID=$!

REGISTERED=0
for _ in $(seq 1 20); do
  if grep -qi "C255D909-D01A-4E81-95F7-E47C03A9EDF9" "$WINE_PREFIX/system.reg" 2>/dev/null; then
    REGISTERED=1
    break
  fi
  if ! kill -0 "$REG_PID" 2>/dev/null; then
    break
  fi
  sleep 1
done

sleep 1
kill "$REG_PID" 2>/dev/null || true
"$WINESERVER_BIN" -k 2>/dev/null || true

if ! grep -qi "C255D909-D01A-4E81-95F7-E47C03A9EDF9" "$WINE_PREFIX/system.reg" 2>/dev/null; then
  echo "ERROR: WebSafer_Damon.OCX CLSID was not found in system.reg (registered=$REGISTERED)." >&2
  exit 1
fi

rm -rf "$WINE_PREFIX/drive_c/temp"

echo ""
echo "Setup complete!"
echo "Start the bridge with:"
echo "  $MODULE_DIR/run_bridge.sh"
