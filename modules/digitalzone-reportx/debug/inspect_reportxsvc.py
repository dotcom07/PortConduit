#!/usr/bin/env python3
"""
Static inspector for DigitalZone REPORTXSvc.exe.

Extracts PE sections, Delphi strings around the uREPORTX4Provider HTTP handler
(/SSO_ETC, /SSO), and optionally disassembles the handler via objdump.
"""

import argparse
import re
import shutil
import struct
import subprocess
from pathlib import Path


def parse_pe_sections(data: bytes) -> list[tuple[str, int, int, int, int]]:
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    nsec = struct.unpack_from("<H", data, pe + 6)[0]
    opt = struct.unpack_from("<H", data, pe + 20)[0]
    image_base = struct.unpack_from("<I", data, pe + 24 + 28)[0]
    sec_off = pe + 24 + opt
    out = []
    for i in range(nsec):
        name, vsz, va, rsz, ra = struct.unpack_from("<8sIIII", data, sec_off + i * 40)
        nm = name.decode("ascii", "ignore").rstrip("\x00")
        out.append((nm, image_base + va, vsz, ra, rsz))
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description="Inspect REPORTXSvc.exe HTTP protocol handler.")
    parser.add_argument(
        "exe",
        nargs="?",
        type=Path,
        default=Path(__file__).resolve().parent.parent
        / ".state/wine_prefix/drive_c/ProgramData/DAMON/REPORTX/REPORTXSvc.exe",
        help="Path to REPORTXSvc.exe",
    )
    parser.add_argument("--disasm", action="store_true", help="Also run objdump on /SSO_ETC handler")
    args = parser.parse_args()

    data = args.exe.read_bytes()
    print(f"File: {args.exe} ({len(data):,} bytes)")

    print("\n=== PE Sections ===")
    code_diff = None
    for nm, va, vsz, ra, rsz in parse_pe_sections(data):
        print(f"  {nm:8s} VA={va:#010x} VSize={vsz:#08x} Raw={ra:#08x} RSize={rsz:#08x}")
        if nm == "CODE":
            code_diff = va - ra

    print("\n=== uREPORTX4Provider / HTTP Endpoints ===")
    anchor = data.find(b"Access-Control-Allow-Origin: *")
    if anchor != -1:
        base = max(0, anchor - 0x400)
        window = data[base : min(len(data), anchor + 0x500)]
        for m in re.finditer(rb"[\x20-\x7e]{3,}", window):
            off = base + m.start()
            va_str = f"VA={off + code_diff:#010x}" if code_diff is not None else ""
            txt = m.group(0).decode("ascii", "replace")
            print(f"  off={off:#08x} {va_str}  {txt}")

    if args.disasm and shutil.which("objdump") and anchor != -1 and code_diff is not None:
        start_va = anchor + code_diff - 0x650
        stop_va = anchor + code_diff + 0x20
        print(f"\n=== objdump ({start_va:#x}..{stop_va:#x}) ===")
        subprocess.run(
            [
                "objdump",
                "-d",
                "-M",
                "intel",
                f"--start-address={start_va:#x}",
                f"--stop-address={stop_va:#x}",
                str(args.exe),
            ],
            check=False,
        )


if __name__ == "__main__":
    main()
