# DigitalZone ICT_REPORTX Bridge

Reproducible Wine setup and native macOS localhost HTTP bridge for viewing DigitalZone `ICT_REPORTX` (`REPORTX.exe`) web certificates on macOS (without a browser extension or Windows VM).

## Observed behavior

Verified on macOS (Apple Silicon) with Chrome/Chromium against Yonsei University's certificate portal (`icert.yonsei.ac.kr`):

- The webpage detects `ICT_REPORTX` as installed (no `ICT_REPORTX_SETUP.exe` download loop) when the bridge responds `HTTP 401` with CORS headers on `GET http://127.0.0.1:65432/SSO_ETC`.
- The webpage fetches the encrypted launch parameter via `POST /servlet/YSBS` (`COMMAND=PREVIEWENC`) and navigates a hidden `<iframe>` to `GET http://127.0.0.1:65432/SSO?PARAM=dzreportx:<payload>`.
- The bridge launches `REPORTX.exe "<PARAM>"` under Wine, opening the FastReport certificate viewer (`TfrxPreview`) on macOS.

### Known limitations

- **Browser support:** Works on Chromium-based browsers (Chrome, Edge, Whale, Opera) and Firefox, which use `http://127.0.0.1:65432`. Safari uses `https://127.0.0.1:65433`, which is not yet served by this bridge.
- **Wine runtime:** Stock Homebrew `wine-stable` 11.0 currently hits an `imm32.dll` / `wow64cpu.dll` crash when `REPORTX.exe` recreates `TMemo` controls. Use a WineCX 26 (`cellar-wine-11.0-cx26`, as shipped with [PortCellar](https://github.com/dotcom07/PortCellar)) or compatible Wine build via `PORTCONDUIT_WINE_BIN`.
- **Printing & PDF saving:** `portconduit setup digitalzone-reportx` automatically registers an A4 PostScript printer (`HP Color LaserJet CP2025`, backed by `wineps.drv` + `portconduit print-sink --mode pdf --open`) that saves print jobs to PDF via Ghostscript (`brew install ghostscript`). You can also register a physical macOS CUPS printer (`--mode cups`) or forward raw PostScript over TCP (`--mode tcp --target 127.0.0.1:9100`) to another Windows print server EXE running under Wine.

## Prerequisites

- macOS (Apple Silicon Macs also require Rosetta 2: `softwareupdate --install-rosetta`)
- Rust toolchain (`cargo`, to build `portconduit` from source) — **no Homebrew, `7zz`, or Python required at runtime**

## Quick start (recommended — native Rust binary + Chrome Native Messaging)

PortConduit never bundles or auto-downloads `ICT_REPORTX_SETUP.exe`. Users download it directly from their certificate portal first:

```sh
# 1. Install PortConduit + open-source WineCX runtime (from repository root):
./script/install.sh

# 2. Download ICT_REPORTX_SETUP.exe from your certificate portal (saves to ~/Downloads/),
#    then install it into an isolated Wine prefix:
./local/bin/portconduit setup digitalzone-reportx ~/Downloads/ICT_REPORTX_SETUP.exe
```

What `portconduit setup digitalzone-reportx` does (all state is stored under ignored `local/`):

1. Creates an isolated Wine prefix at `local/prefixes/digitalzone-reportx`.
2. Runs your downloaded `ICT_REPORTX_SETUP.exe /VERYSILENT` and stops the Wine session once the core installation succeeds, avoiding hangs in `ImageSaferInstaller.exe`.
3. Extracts `WebSafer_Damon.OCX`, `MaCommAPI.DLL`, `MSVCP60.DLL`, and `MACS.dll` directly from `ImageSaferInstaller.exe` in pure Rust (`flate2` NSIS-2 Deflate) without `7zz` or running the screen-capture driver installer.
4. Downloads Microsoft's official Visual C++ 6.0 redistributable (`VC6RedistSetup_deu.exe`), extracts `mfc42.dll` directly in pure Rust (`cab`), and copies it to `syswow64`.
5. Registers `WebSafer_Damon.OCX` (`{C255D909-D01A-4E81-95F7-E47C03A9EDF9}`) via `regsvr32 /s`.

### Connect Chrome (zero background server via Native Messaging)

1. Install **[PortConduit Bridge](https://chromewebstore.google.com/detail/ccocdilknjamilicicfelonicafkpjom)** from the Chrome Web Store.
2. Click **Connect Native Messaging** in `PortConduit.app` (**Modules & Browser**), or run:
   ```sh
   ./local/bin/portconduit native-host install
   ```
   *(Defaults to the official Chrome Web Store ID `ccocdilknjamilicicfelonicafkpjom`. For unpacked local development builds, pass `--extension-id <YOUR_EXTENSION_ID>`.)*
3. Open your certificate viewing link in Chrome — `REPORTX.exe` launches on demand with no persistent terminal or open TCP port.

*(Optional HTTP fallback: run `./local/bin/portconduit serve` to listen on `http://127.0.0.1:65432`.)*

## Debugging & inspection helpers (`debug/`)

- `debug/inspect_inno.py`: Decodes Inno Setup 6.7.0 `TSetupHeader` metadata and `zlb` chunks in `ICT_REPORTX_SETUP.exe`.
- `debug/inspect_reportxsvc.py`: Inspects `REPORTXSvc.exe` endpoints (`/SSO_ETC`, `/SSO`) and optionally disassembles the HTTP handler with `objdump`.
- `debug/inspect_reportx_pe.py`: Scans `REPORTX.exe` and MarkAny companion DLLs/OCX for COM, URL, and printer strings.
- `debug/inspect_printing.py`: Checks Wine `winspool.so` CUPS linkage, `localspl.so` pipe support, Ghostscript/CUPS tools, and registered Wine prefix printers.
- `debug/test_bridge.sh`: Runs HTTP smoke tests against `http://127.0.0.1:65432`.

See [NOTES.md](NOTES.md) for the full technical breakdown.
