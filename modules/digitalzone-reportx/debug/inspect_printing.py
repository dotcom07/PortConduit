#!/usr/bin/env python3
"""
Diagnostic helper for debugging Wine printing in PortConduit.

Checks:
  1. Whether Wine's winspool.so was built with libcups support
  2. Whether localspl.so supports Unix pipe ports (PORT_IS_PIPE)
  3. Available Ghostscript (`gs`) and macOS CUPS printers (`lpstat -p`)
  4. Registered printers, ports, Status, and Default DevMode inside a Wine prefix
"""

import argparse
import re
import shutil
import subprocess
from pathlib import Path

MODULE_DIR = Path(__file__).resolve().parent.parent
REPO_ROOT = MODULE_DIR.parent.parent


def check_binary_strings(path: Path, needles: tuple[str, ...]) -> list[str]:
    if not path.is_file():
        return []
    raw = path.read_bytes()
    return [n for n in needles if n.encode("ascii") in raw]


def main() -> None:
    parser = argparse.ArgumentParser(description="Inspect Wine and macOS printing configuration.")
    parser.add_argument(
        "--prefix",
        type=Path,
        default=REPO_ROOT / "local/prefixes/digitalzone-reportx",
        help="Wine prefix path",
    )
    parser.add_argument(
        "--wine-root",
        type=Path,
        default=REPO_ROOT / "local/runtime/cellar-wine-11.0-cx26",
        help="Wine runtime root directory",
    )
    args = parser.parse_args()

    print("=== 1. Wine printing libraries ===")
    winspool_so = args.wine_root / "lib/wine/x86_64-unix/winspool.so"
    localspl_so = args.wine_root / "lib/wine/x86_64-unix/localspl.so"
    print(f"winspool.so exists: {winspool_so.is_file()}")
    print(
        "  CUPS symbols:",
        check_binary_strings(winspool_so, ("libcups.2.dylib", "cupsGetDests", "get_ppd")),
    )
    print(f"localspl.so exists: {localspl_so.is_file()}")
    print(
        "  Pipe/LPR support:",
        check_binary_strings(localspl_so, ("pipe_start_doc", "printing with:", "/bin/sh")),
    )

    print("\n=== 2. Host PDF & CUPS tools ===")
    print("gs:", shutil.which("gs") or "not found")
    print("lpr:", shutil.which("lpr") or "not found")
    lp = subprocess.run(["lpstat", "-p"], capture_output=True, text=True)
    if lp.returncode == 0 and lp.stdout.strip():
        for line in lp.stdout.strip().splitlines():
            print(" ", line)
    else:
        print("  (no macOS CUPS printers or lpstat unavailable)")

    print(f"\n=== 3. Wine prefix printers ({args.prefix}) ===")
    sys_reg = args.prefix / "system.reg"
    if not sys_reg.is_file():
        print("  (system.reg not found)")
        return
    txt = sys_reg.read_text(encoding="utf-8", errors="replace")
    pat = re.compile(
        r"^\[System\\\\ControlSet001\\\\Control\\\\Print\\\\Printers\\\\([^\\\]]+)\].*?(?=^\[|\Z)",
        re.M | re.S,
    )
    matches = list(pat.finditer(txt))
    if not matches:
        print("  (no printers registered)")
    for m in matches:
        name = m.group(1)
        block = m.group(0)
        port = re.search(r'^"Port"="([^"]*)"', block, re.M)
        status = re.search(r'^"Status"=dword:([0-9a-fA-F]+)', block, re.M)
        has_devmode = '"Default DevMode"=hex:' in block
        print(f"  Printer: {name}")
        print(f"    Port:            {port.group(1) if port else '<none>'}")
        print(f"    Status:          0x{status.group(1) if status else '0'}")
        print(f"    Default DevMode: {has_devmode}")


if __name__ == "__main__":
    main()
