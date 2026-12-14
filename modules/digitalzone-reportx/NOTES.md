# DigitalZone ICT_REPORTX Technical Notes

## 1. Browser-to-daemon protocol

Observed on `icert.yonsei.ac.kr/servlet/YSID?COMMAND=MAILVIEW&...` and `ys1.0/js/reportx.js`:

1. **Installation check (`request2Plugin()`):**
   - Polls `GET http://127.0.0.1:65432/SSO_ETC` every 1–2 seconds via XHR.
   - On connection failure (`ERR_CONNECTION_REFUSED`, status `0`), triggers download of `ICT_REPORTX_SETUP.exe` and keeps the installation prompt open.
   - The real Windows daemon (`REPORTXSvc.exe`, unit `uREPORTX4Provider`) returns `HTTP 401` with `Access-Control-Allow-Origin: *` when `/SSO_ETC` is requested without query parameters (and `HTTP 200` for `CLOSE`, `ISPROGRAM`, `ISFONTSNAME`, or `ISFONTSFILE`).
   - Receiving `HTTP 401` satisfies the browser check and immediately advances to fetching the report token.

2. **Encrypted token fetch & viewer launch (`reportx.js`):**
   - `reportx.initialize()` selects the local daemon prefix by `navigator.userAgent`:
     - Chrome / Firefox / Edge / Whale / Opera: `http://127.0.0.1:65432/SSO?PARAM=dzreportx:`
     - Safari / IE / other: `https://127.0.0.1:65433/SSO?PARAM=dzreportx:`
   - `reportx.preview(...)` posts form metadata (`COMMAND=PREVIEWENC`) to `/servlet/YSBS`, receiving `{ res: "<encrypted_payload>" }`.
   - `reportx.showReport(d.res)` navigates a hidden `<iframe id="reportx_">` to `reportx.prefix + d.res`.
   - The local daemon receives `/SSO?PARAM=dzreportx:<payload>` and spawns `REPORTX.exe "<PARAM>"`.

## 2. Installer structure (`ICT_REPORTX_SETUP.exe`)

- 32-bit Windows PE, Inno Setup 6.7.0, Authenticode-signed by KICA (Korea Information Certificate Authority).
- Installs into `{commonappdata}\DAMON\REPORTX\` (`C:\ProgramData\DAMON\REPORTX\`):
  - `REPORTXSvc.exe` (32-bit Delphi Indy HTTP/HTTPS daemon)
  - `REPORTX.exe` (32-bit Delphi FastReport `TfrxPreview` viewer)
  - `REPORTX.ini`, `VER`, `libeay32.dll`, `ssleay32.dll`
  - `MaApi_DAMON.dll`, `MAePageSAFERDAMON.dll`, `MaPrintInfo_Damon.dat` (MarkAny ePageSAFER DAMON)
  - `ImageSaferInstaller.exe` (NSIS-2 bundle containing `WebSafer_Damon.OCX`, `MaCommAPI.DLL`, `MACS.dll`, `MSVCP60.DLL`, and `markany_ImageSafer_v5.20.1210.exe`)

## 3. macOS + Wine troubleshooting log

1. **Homebrew Wine 11.0 WoW64 `imm32` crash:**
   - Launching `REPORTX.exe` under stock Homebrew `wine-stable` 11.0 crashes inside `wow64cpu.dll` (`EXCEPTION_ACCESS_VIOLATION` followed by `Exception frame is not in stack limits`) when `TReportViewerForm` destroys and recreates `TMemo` controls with IME subclassing.
   - Switching to a WineCX 26 (`cellar-wine-11.0-cx26`) build resolves the crash completely.

2. **`WebSafer_Damon.OCX` COM dependency:**
   - `TReportViewerForm` instantiates `WebSafer_Damon1` (`CLSID {C255D909-D01A-4E81-95F7-E47C03A9EDF9}`).
   - Running the full `ImageSaferInstaller.exe` stalls under Wine because of its nested screen-capture installer (`markany_ImageSafer_v5.20.1210.exe`).
   - Statically extracting `WebSafer_Damon.OCX`, `MaCommAPI.DLL`, `MACS.dll`, and `MSVCP60.DLL` from `ImageSaferInstaller.exe` via `7zz`, providing official Microsoft VC6 `mfc42.dll`, and registering `WebSafer_Damon.OCX` via `regsvr32 /s` satisfies `TReportViewerForm` cleanly.

3. **Replacing `REPORTXSvc.exe` with a native macOS HTTP bridge:**
   - Under Wine, `REPORTXSvc.exe` throws a Delphi `EIdOSSLLoadingCertError` / `EIdOSSLLoadingKeyError` during HTTPS (`65433`) startup before listening on HTTP (`65432`).
   - Implementing the `/SSO_ETC` and `/SSO?PARAM=...` endpoints directly in `portconduit` (both Chrome Native Messaging stdio host and localhost HTTP fallback on `127.0.0.1:65432`) avoids running a Wine background service and passes `PARAM` directly to Wine `REPORTX.exe`.

## 4. Printing & PDF saving debugging log

1. **Why printing failed initially (`Printer driver was not installed`):**
   - Inspecting `cellar-wine-11.0-cx26/lib/wine/x86_64-unix/winspool.so` showed no `libcups.2.dylib` linkage/symbols (`cupsGetDests` absent), so Wine enumerated zero macOS CUPS printers (`EnumPrintersA` returned 0).
   - However, `localspl.so` **does** include `pipe_start_doc` (`PORT_IS_PIPE`, ports starting with `|`) and `wineps.drv` embeds a fallback PostScript PPD.

2. **`REPORTX.exe` printer validation checks (observed via static string analysis):**
   - Checks that at least one printer is installed, a default printer is set, `Default DevMode` is readable (A4 paper size, `dmCopies == 1`), `Status` is not paused, and `cJobs == 0`.
   - Rejects printer pooling if `PortName` contains a comma `,`.
   - Blocks specific port strings (`COM1`–`COM4`, `FILE`, `MSFAX`, `OneNote`, `ForDocs`, `5D PDF Creator Port`, etc.) and blacklisted virtual driver names from `http://uni.webminwon.com/UpDate/ActiveX/PrintInfo.txt` (`[BK_List]`).

3. **Pure-Wine `wineps.drv` + `PORT_IS_PIPE` solution (`portconduit printer install` & `print-sink`):**
   - Writing a printer key under `HKLM\System\CurrentControlSet\Control\Print\Printers\<HardwareModelName>` with `Print Processor = "wineps"`, `Status = dword:04000000` (`PRINTER_STATUS_DRIVER_UPDATE_NEEDED`), `PPD Overrides\DefaultPageSize = "A4"`, and a comma-free `Port` (`|'<portconduit>' print-sink ...`) causes Wine's `OpenPrinterW` to automatically invoke `update_driver()`, generate the PPD, register `wineps.drv` across architectures, and populate an A4 `Default DevMode`.
   - When `REPORTX.exe` prints, `wineps.drv` renders the GDI pages to PostScript (`%!PS-Adobe-3.0`) and `localspl.so` pipes it directly into `portconduit print-sink`:
     - `--mode pdf`: converts PostScript to PDF via Ghostscript (`gs`, fallback `cupsfilter`) and saves/opens it on macOS.
     - `--mode tcp --target 127.0.0.1:9100`: streams raw PostScript over localhost TCP to another Windows print-server executable (such as a Raw TCP/9100 PDF virtual printer running under Wine), enabling EXE-to-EXE print communication.
     - `--mode cups --printer <name>`: converts PostScript to PDF first (required on macOS Sonoma+ where CUPS removed PostScript input filters) and submits via `/usr/bin/lpr -P`.
