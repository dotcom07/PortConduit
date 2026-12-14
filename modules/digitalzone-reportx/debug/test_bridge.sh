#!/usr/bin/env bash
set -euo pipefail

PORT="${REPORTX_PORT:-65432}"
BASE="http://127.0.0.1:${PORT}"

echo "=== 1. GET /health ==="
curl -i -sS --max-time 3 "${BASE}/health"
echo ""

echo "=== 2. GET /SSO_ETC (expect 401 + CORS/PNA headers) ==="
curl -i -sS --max-time 3 "${BASE}/SSO_ETC"
echo ""

echo "=== 3. GET /SSO_ETC?ISPROGRAM=1 (expect 200) ==="
curl -i -sS --max-time 3 "${BASE}/SSO_ETC?ISPROGRAM=1"
echo ""

echo "=== 4. OPTIONS /SSO_ETC (CORS preflight) ==="
curl -i -sS -X OPTIONS --max-time 3 "${BASE}/SSO_ETC"
echo ""
