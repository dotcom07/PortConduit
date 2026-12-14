#!/usr/bin/env bash
set -euo pipefail

MODULE_DIR="$(cd "$(dirname "$0")" && pwd)"
export PORTCONDUIT_STATE_DIR="${PORTCONDUIT_STATE_DIR:-$MODULE_DIR/.state}"
export REPORTX_PORT="${REPORTX_PORT:-65432}"

exec python3 "$MODULE_DIR/reportx_bridge.py" "$@"
