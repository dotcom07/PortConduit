# PortConduit macOS App (SwiftUI)

Native macOS 14+ SwiftUI interface for **PortConduit**, mirroring [PortCellar](https://github.com/dotcom07/PortCellar)'s clean separation between a SwiftUI front-end and a native Rust CLI back-end (`portconduit`).

## Features

- **Containers**: Create isolated virtual Windows `drive_c` folders, open `drive_c` in Finder, install any `.exe` using either **Interactive Wizard** or **Silent (`/VERYSILENT`)** mode, and launch Windows executables.
- **Modules & Browser**: Manage declarative compatibility modules (e.g. `digitalzone-reportx`) using user-downloaded installers, open the published Chrome Web Store listing for **PortConduit Bridge**, and register Chrome Native Messaging with one click (with advanced options for unpacked extension IDs and the local HTTP fallback bridge).
- **Printers & PDF**: Attach native PDF Auto-Save (`HP Color LaserJet CP2025`), physical macOS CUPS printers, or EXE-to-EXE TCP 9100 printers per container.
- **Wine Runtime**: Check WineCX and Ghostscript PDF engine status, install the verified open-source WineCX 26.3.0 runtime with one click, and check for or install verified in-app updates (**Check for Updates…** in the app menu or **App Updates** card).

## Build & bundle

From the repository root:

```sh
./script/build_app.sh
open local/dist/PortConduit.app
```
