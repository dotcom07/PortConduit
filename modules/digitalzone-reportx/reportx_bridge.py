#!/usr/bin/env python3
"""
macOS local HTTP bridge emulating DigitalZone REPORTXSvc.exe on 127.0.0.1:65432
and launching REPORTX.exe via Wine.

Protocol observed on icert.yonsei.ac.kr (KICA / DigitalZone ICT_REPORTX):
  1. Page polls GET http://127.0.0.1:65432/SSO_ETC
     -> Real REPORTXSvc.exe returns HTTP 401 with Access-Control-Allow-Origin: *
        when no query parameters are passed. Receiving HTTP 401 (instead of a
        connection error) tells the page that ICT_REPORTX is installed.
  2. Page fetches encrypted payload via POST /servlet/YSBS (COMMAND=PREVIEWENC)
     and loads a hidden iframe to:
     GET http://127.0.0.1:65432/SSO?PARAM=dzreportx:<encrypted_payload>
  3. Bridge receives PARAM and spawns Wine REPORTX.exe "<PARAM>".
"""

import argparse
import glob
import http.server
import os
import shutil
import socketserver
import subprocess
import time
import urllib.parse
from pathlib import Path

MODULE_DIR = Path(__file__).resolve().parent
REPO_ROOT = MODULE_DIR.parent.parent
DEFAULT_STATE_DIR = Path(
    os.environ.get("PORTCONDUIT_STATE_DIR", str(MODULE_DIR / ".state"))
)


def detect_wine_bin(explicit: str | None = None) -> Path:
    candidates: list[Path] = []
    if explicit:
        candidates.append(Path(explicit))
    for env_var in ("PORTCONDUIT_WINE_BIN", "REPORTX_WINE_BIN"):
        val = os.environ.get(env_var)
        if val:
            candidates.append(Path(val))

    # Standard PortConduit / PortCellar open-source runtime locations
    glob_patterns = [
        str(REPO_ROOT / "local/runtime/*/bin/wine"),
        str(REPO_ROOT / ".portconduit/runtimes/*/bin/wine"),
        str(Path.home() / "Library/Application Support/PortConduit/runtimes/*/bin/wine"),
        "/Applications/PortCellar.app/Contents/SharedSupport/Runtime/*/bin/wine",
        str(Path.home() / "Applications/PortCellar.app/Contents/SharedSupport/Runtime/*/bin/wine"),
        str(Path.home() / "Library/Application Support/PortCellar/runtimes/*/bin/wine"),
    ]
    for pat in glob_patterns:
        for match in sorted(glob.glob(pat), reverse=True):
            candidates.append(Path(match))

    which_wine = shutil.which("wine")
    if which_wine:
        candidates.append(Path(which_wine))

    for c in candidates:
        if c.exists() and os.access(c, os.X_OK):
            return c
    return candidates[0] if candidates else Path("wine")


class BridgeConfig:
    def __init__(
        self,
        host: str,
        port: int,
        wine_bin: Path,
        wine_prefix: Path,
        state_dir: Path,
        debug: bool,
        sso_etc_code: int,
    ) -> None:
        self.host = host
        self.port = port
        self.wine_bin = wine_bin
        self.wine_prefix = wine_prefix
        self.state_dir = state_dir
        self.state_dir.mkdir(parents=True, exist_ok=True)
        self.reportx_dir = wine_prefix / "drive_c" / "ProgramData" / "DAMON" / "REPORTX"
        self.reportx_exe = self.reportx_dir / "REPORTX.exe"
        self.debug = debug
        self.sso_etc_code = sso_etc_code
        self.log_file = self.state_dir / "bridge.log"
        self.wine_log_file = self.state_dir / "reportx_wine.log"
        self.last_param_file = self.state_dir / "last_param.txt"

    def log(self, msg: str) -> None:
        ts = time.strftime("%Y-%m-%d %H:%M:%S")
        line = f"[{ts}] {msg}"
        print(line, flush=True)
        try:
            with self.log_file.open("a", encoding="utf-8") as f:
                f.write(line + "\n")
        except Exception:
            pass

    def launch_reportx(self, param: str) -> bool:
        if not self.reportx_exe.exists():
            self.log(f"ERROR: REPORTX.exe not found at {self.reportx_exe}")
            return False

        if self.debug:
            try:
                self.last_param_file.write_text(param, encoding="utf-8")
            except Exception as e:
                self.log(f"WARN: could not write last_param.txt: {e}")

        env = os.environ.copy()
        env["WINEPREFIX"] = str(self.wine_prefix)
        env["MVK_CONFIG_LOG_LEVEL"] = "0"
        env.setdefault("WINEDEBUG", "-all")
        env.setdefault("LANG", "ko_KR.UTF-8")

        wine_log = self.wine_log_file.open("a", encoding="utf-8")
        self.log(f"Launching REPORTX.exe (param_len={len(param)}) via {self.wine_bin}")
        subprocess.Popen(
            [str(self.wine_bin), str(self.reportx_exe), param],
            cwd=str(self.reportx_dir),
            env=env,
            stdout=wine_log,
            stderr=wine_log,
            start_new_session=True,
        )
        return True


def make_handler(cfg: BridgeConfig):
    class ReportXHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def _send(
            self,
            code: int,
            body: str,
            content_type: str = "text/plain; charset=utf-8",
        ) -> None:
            raw = body.encode("utf-8")
            self.send_response(code)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "*")
            self.send_header("Access-Control-Allow-Private-Network", "true")
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(raw)

        def do_OPTIONS(self) -> None:
            cfg.log(f"OPTIONS {self.path}")
            self._send(200, "")

        def do_GET(self) -> None:
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            qs = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
            cfg.log(
                f"GET {path} query_keys={list(qs.keys())} raw_query_len={len(parsed.query)}"
            )

            if path == "/health":
                ok = cfg.reportx_exe.exists()
                self._send(200 if ok else 503, "ok" if ok else "missing REPORTX.exe")
                return

            if path == "/SSO_ETC":
                if "CLOSE" in qs:
                    self._send(200, "200")
                    return
                if any(k in qs for k in ("ISPROGRAM", "ISFONTSNAME", "ISFONTSFILE")):
                    self._send(200, "200")
                    return
                self._send(cfg.sso_etc_code, str(cfg.sso_etc_code))
                return

            if path == "/SSO":
                param_vals = qs.get("PARAM")
                if not param_vals or not param_vals[0]:
                    self._send(401, "401")
                    return

                # Preserve literal '+' inside base64 payloads by decoding raw query slice
                raw_param = None
                for part in parsed.query.split("&"):
                    if part.startswith("PARAM="):
                        raw_param = urllib.parse.unquote(part[len("PARAM=") :])
                        break
                param = raw_param if raw_param is not None else param_vals[0]

                if cfg.debug:
                    cfg.log(f"/SSO PARAM prefix={param[:60]!r} total_len={len(param)}")
                else:
                    scheme = param.split(":", 1)[0] if ":" in param else "<unknown>"
                    cfg.log(f"/SSO PARAM scheme={scheme!r} total_len={len(param)}")

                if cfg.launch_reportx(param):
                    self._send(200, "200")
                else:
                    self._send(500, "500")
                return

            self._send(404, "404")

        def log_message(self, format: str, *args) -> None:
            return

    return ReportXHandler


class ReusableTCPServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Local HTTP bridge for DigitalZone ICT_REPORTX on macOS + Wine."
    )
    parser.add_argument("--host", default="127.0.0.1", help="Bind address (default: 127.0.0.1)")
    parser.add_argument(
        "--port",
        type=int,
        default=int(os.environ.get("REPORTX_PORT", "65432")),
        help="Listen port (default: 65432)",
    )
    parser.add_argument("--wine", default=None, help="Path to Wine binary")
    parser.add_argument(
        "--state-dir",
        default=str(DEFAULT_STATE_DIR),
        help="Directory for logs and default Wine prefix (default: ./.state)",
    )
    parser.add_argument(
        "--prefix",
        default=os.environ.get("REPORTX_WINEPREFIX"),
        help="Path to Wine prefix (default: <state-dir>/wine_prefix)",
    )
    parser.add_argument(
        "--sso-etc-code",
        type=int,
        default=int(os.environ.get("REPORTX_SSO_ETC_CODE", "401")),
        help="HTTP status returned on bare /SSO_ETC (default: 401, matching REPORTXSvc.exe)",
    )
    parser.add_argument(
        "--debug",
        action="store_true",
        default=os.environ.get("REPORTX_DEBUG", "0") == "1",
        help="Write received PARAM to last_param.txt and log parameter prefix (contains personal token!)",
    )
    args = parser.parse_args()

    state_dir = Path(args.state_dir).expanduser().resolve()
    wine_prefix = (
        Path(args.prefix).expanduser().resolve()
        if args.prefix
        else (state_dir / "wine_prefix")
    )
    wine_bin = detect_wine_bin(args.wine)

    cfg = BridgeConfig(
        host=args.host,
        port=args.port,
        wine_bin=wine_bin,
        wine_prefix=wine_prefix,
        state_dir=state_dir,
        debug=args.debug,
        sso_etc_code=args.sso_etc_code,
    )

    cfg.log(f"Starting REPORTX macOS bridge on http://{cfg.host}:{cfg.port}")
    cfg.log(f"WINE_BIN={cfg.wine_bin}")
    cfg.log(f"WINE_PREFIX={cfg.wine_prefix}")
    cfg.log(f"REPORTX_EXE_EXISTS={cfg.reportx_exe.exists()} DEBUG={cfg.debug}")

    handler = make_handler(cfg)
    with ReusableTCPServer((cfg.host, cfg.port), handler) as httpd:
        try:
            httpd.serve_forever()
        except KeyboardInterrupt:
            cfg.log("Stopping bridge")


if __name__ == "__main__":
    main()
