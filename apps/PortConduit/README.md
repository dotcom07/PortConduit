# PortConduit macOS App (SwiftUI)

Native macOS 14+ SwiftUI interface for **PortConduit**, mirroring [PortCellar](https://github.com/dotcom07/PortCellar)'s clean separation between a SwiftUI front-end and a native Rust CLI back-end (`portconduit`).

## Features

- **Containers**: Create isolated virtual Windows `drive_c` folders, open `drive_c` in Finder, install any `.exe` using either **Interactive Wizard** or **Silent (`/VERYSILENT`)** mode, and launch Windows executables.
- **Modules & Browser**: Manage declarative compatibility modules (e.g. `digitalzone-reportx`) using user-downloaded installers, reveal the Chrome MV3 `extension/` folder, register Chrome Native Messaging with one click, or toggle the local HTTP fallback bridge.
- **Printers & PDF**: Attach native PDF Auto-Save (`HP Color LaserJet CP2025`), physical macOS CUPS printers, or EXE-to-EXE TCP 9100 printers per container.
- **Wine Runtime**: Check WineCX status and install the verified open-source WineCX 26.3.0 runtime with one click.

## Build & bundle

From the repository root:

```sh
./script/build_app.sh
open local/dist/PortConduit.app
```
