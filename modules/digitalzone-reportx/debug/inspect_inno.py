#!/usr/bin/env python3
"""
Static inspector for Inno Setup 6.7.0 installers (such as ICT_REPORTX_SETUP.exe).

Decodes the LZMA1 setup header block (TSetupHeader), prints installed file/registry/run
entries, and lists zlb\x1a compressed file chunks.
"""

import argparse
import lzma
import re
import struct
import zlib
from pathlib import Path


def read_inno6_block(data: bytes, base: int) -> tuple[bytes, int]:
    crc, stored_size, comp = struct.unpack_from("<IQB", data, base)
    pos = base + 13
    end = pos + stored_size
    raw = bytearray()
    while pos < end:
        chunk_crc = struct.unpack_from("<I", data, pos)[0]
        pos += 4
        take = min(4096, end - pos)
        chunk = data[pos : pos + take]
        calc = zlib.crc32(chunk) & 0xFFFFFFFF
        if calc != chunk_crc:
            raise ValueError(f"Chunk CRC mismatch at {pos}: got {calc:#x}, expected {chunk_crc:#x}")
        raw.extend(chunk)
        pos += take

    if comp == 0:
        return bytes(raw), end

    props = raw[0]
    lc = props % 9
    rem = props // 9
    lp = rem % 5
    pb = rem // 5
    dict_size = struct.unpack_from("<I", raw, 1)[0]
    dec = lzma.LZMADecompressor(
        format=lzma.FORMAT_RAW,
        filters=[{"id": lzma.FILTER_LZMA1, "lc": lc, "lp": lp, "pb": pb, "dict_size": dict_size}],
    )
    return dec.decompress(bytes(raw[5:])), end


def main() -> None:
    parser = argparse.ArgumentParser(description="Inspect Inno Setup 6.7.0 installer metadata.")
    parser.add_argument("installer", type=Path, help="Path to ICT_REPORTX_SETUP.exe")
    args = parser.parse_args()

    data = args.installer.read_bytes()
    print(f"File: {args.installer} ({len(data):,} bytes)")

    markers = [m.start() for m in re.finditer(rb"Inno Setup Setup Data \([^)]+\)", data)]
    for m in markers:
        ver = data[m : m + 64].split(b"\x00", 1)[0].decode("ascii", "replace")
        print(f"Marker at {m:#x}: {ver}")

    if len(markers) < 2:
        raise SystemExit("Could not locate Inno Setup 6.x overlay Setup Data marker.")

    hdr_marker = markers[-1]
    search_window = data[hdr_marker + 64 : hdr_marker + 64 + 128]
    block_rel = None
    for off in range(0, len(search_window) - 18):
        if search_window[off + 12] == 1 and search_window[off + 17] == 0x5D:
            block_rel = off
            break
    if block_rel is None:
        raise SystemExit("Could not locate LZMA1 TSetupHeader block.")

    base1 = hdr_marker + 64 + block_rel
    hdr1, base2 = read_inno6_block(data, base1)
    hdr2, _ = read_inno6_block(data, base2)
    print(f"Decoded Header1={len(hdr1):,} bytes, Header2={len(hdr2):,} bytes")

    print("\n=== Manifest / Install / Registry / Run Strings (UTF-16LE) ===")
    keywords = (
        ".exe", ".dll", ".ocx", ".ini", ".dat", "reportx", "dzreportx",
        "imagesafer", "{app}", "{sys}", "{commonappdata}", "run", "netsh", "certutil",
    )
    seen = set()
    for m in re.finditer(rb"(?:[\x20-\x7e]\x00){3,}", hdr1):
        s = m.group(0).decode("utf-16le")
        if s not in seen and any(k in s.lower() for k in keywords):
            seen.add(s)
            print(" ", s)

    zlbs = [m.start() for m in re.finditer(rb"zlb\x1a", data)]
    print(f"\n=== Compressed File Chunks (zlb\\x1a): {len(zlbs)} ===")
    for idx, z in enumerate(zlbs):
        nxt = zlbs[idx + 1] if idx + 1 < len(zlbs) else hdr_marker
        print(f"  [{idx:2d}] offset={z:#09x} compressed_span={nxt - z:9d} bytes prop={data[z + 4]:#04x}")


if __name__ == "__main__":
    main()
