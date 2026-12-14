#!/usr/bin/env python3
"""
Static inspector for REPORTX.exe and MarkAny companion binaries (MaApi_DAMON.dll,
MAePageSAFERDAMON.dll, WebSafer_Damon.OCX).
"""

import argparse
import re
from pathlib import Path

DEFAULT_BASE = Path(__file__).resolve().parent.parent / ".state/wine_prefix/drive_c"


def scan_strings(path: Path, patterns: tuple[str, ...]) -> None:
    if not path.exists():
        print(f"[SKIP] Missing: {path}")
        return
    data = path.read_bytes()
    print(f"\n=== {path.name} ({len(data):,} bytes) ===")
    hits = []
    for s in sorted(set(re.findall(rb"[\x20-\x7e]{5,}", data))):
        st = s.decode("ascii")
        low = st.lower()
        if any(p in low for p in patterns):
            hits.append(st)
    for h in hits[:80]:
        print(" ", h)
    if len(hits) > 80:
        print(f"  ... ({len(hits) - 80} more)")


def main() -> None:
    parser = argparse.ArgumentParser(description="Inspect REPORTX.exe and MarkAny binaries.")
    parser.add_argument(
        "--prefix-c",
        type=Path,
        default=DEFAULT_BASE,
        help="Path to Wine prefix drive_c directory",
    )
    args = parser.parse_args()

    app = args.prefix_c / "ProgramData/DAMON/REPORTX"
    sys32 = args.prefix_c / "windows/syswow64"
    if not sys32.exists():
        sys32 = args.prefix_c / "windows/system32"

    scan_strings(
        app / "REPORTX.exe",
        (
            "websafer", "imagesafer", "maepage", "dzreportx", "showreport",
            "webminwon", "virtual", "vmware", "vbox", "wine", "tfrxpdf",
        ),
    )
    scan_strings(
        sys32 / "MaApi_DAMON.dll",
        ("printer", "virtual", "epagesafer", "maprintinfo", "imacopy"),
    )
    scan_strings(
        sys32 / "MAePageSAFERDAMON.dll",
        ("printer", "virtual", "err_printer", "copydec", "maprint"),
    )
    scan_strings(
        sys32 / "WebSafer_Damon.OCX",
        ("websafer", "mfc42", "msvcp", "markany", "dllregister", "clsid"),
    )


if __name__ == "__main__":
    main()
