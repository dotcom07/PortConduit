# PortConduit — General Windows EXEs & Browser Bridges on macOS

**PortConduit** is an open-source macOS toolkit (native Rust CLI + SwiftUI desktop app + Chromium MV3 extension) for running general non-gaming Windows executables inside isolated virtual Windows containers (`drive_c`), attaching PDF/CUPS/TCP printers, and bridging local browser-to-Wine protocols (such as legacy helper daemons used by Korean web certificate and document viewers).

> [!NOTE]
> **Early stage — working native Rust CLI, SwiftUI macOS app, Chrome Native Messaging host, and first bridge module.**
> PortConduit is developed separately from its sister project
> [PortCellar](https://github.com/dotcom07/PortCellar).

## Modules, desktop app & browser extension

Browse the [module catalog](modules/README.md):

- **[PortConduit.app (SwiftUI macOS GUI)](apps/PortConduit/README.md)** — Point-and-click desktop app for non-developers: install the WineCX runtime, manage virtual Windows containers (`drive_c`), drag/pick any `.exe` installer in either **Interactive Wizard** or **Silent (`/VERYSILENT`)** mode, configure virtual PDF / macOS CUPS / TCP printers, and register Chrome Native Messaging.
- **[DigitalZone ICT_REPORTX](modules/digitalzone-reportx/README.md)** — Reproducible Wine prefix setup (pure Rust NSIS & CAB extraction, zero `7zz`/Homebrew required), Chrome Native Messaging host, and localhost HTTP fallback (`127.0.0.1:65432`) verified on Yonsei University `icert.yonsei.ac.kr`.
- **[Chrome Extension (MV3)](extension/README.md)** — Connects supported certificate portals to PortConduit via **Chrome Native Messaging** (zero background server, zero open TCP port, no Mixed Content or Local Network Access issues), with automatic fallback to `http://127.0.0.1:65432`.

## Quick start

### Option A — macOS Desktop App (`PortConduit.app`, recommended for non-developers)

```sh
# Build PortConduit.app (bundles the Rust CLI + Chrome extension)
./script/build_app.sh
open ./local/dist/PortConduit.app
```

From the app sidebar you can:
1. Open **Wine Runtime** to install the open-source `cellar-wine-11.0-cx26` runtime and verify/install the **Ghostscript (`gs`) PDF engine** (one-click via Homebrew or standalone macOS `.pkg` with no Terminal required).
2. Open **Containers** or **Modules & Browser**, pick an installer `.exe` you downloaded from your vendor/portal, choose **Interactive Wizard** (standard Windows Next/Install/Finish GUI) or **Silent Auto-Install**, and optionally attach a PDF/CUPS/TCP printer.
3. Open **Containers (`drive_c`)** to browse installed Windows folders in Finder, run any `.exe`, or manage printers.
4. Open **Modules & Browser** to reveal the bundled Chrome extension folder and register Chrome Native Messaging with one click.

### Option B — CLI

```sh
# 1. Install PortConduit + open-source WineCX 26.3.0 runtime
./script/install.sh

# 2. Load extension/ in Chrome (chrome://extensions -> Developer mode -> Load unpacked)
#    and register Chrome Native Messaging (zero background server needed):
./local/bin/portconduit native-host install --extension-id <YOUR_EXTENSION_ID>

# 3. Open your certificate portal in Chrome — the site downloads ICT_REPORTX_SETUP.exe
#    to ~/Downloads/ because it is not installed yet. Install it into PortConduit:
#    (add --interactive to click through the Windows wizard, or --silent for unattended install)
./local/bin/portconduit setup digitalzone-reportx ~/Downloads/ICT_REPORTX_SETUP.exe --interactive

# 4. Reload the certificate page in Chrome -> REPORTX.exe opens and prints to PDF!
```

PortConduit **never bundles, redistributes, or auto-downloads third-party vendor installers** such as `ICT_REPORTX_SETUP.exe`; users always download the installer directly from their own portal.

You can also manage virtual Windows containers, install arbitrary `.exe` installers, attach printers to any container, or run any standalone Windows `.exe` (with or without printing):

```sh
# Manage virtual Windows containers (isolated drive_c prefixes)
./local/bin/portconduit container list
./local/bin/portconduit container create my-app
./local/bin/portconduit container open my-app

# Install any Windows installer into a container (interactive wizard or --silent)
./local/bin/portconduit install ~/Downloads/MySetup.exe --prefix my-app --interactive --printer pdf

# Inspect declarative modules (modules/*/module.toml)
./local/bin/portconduit modules list
./local/bin/portconduit modules inspect digitalzone-reportx

# Run a plain Windows EXE (no printer, no browser bridge)
./local/bin/portconduit run path/to/app.exe --prefix my-app

# Run any Windows EXE with a virtual PDF printer attached (or --with-printer cups / tcp)
./local/bin/portconduit run path/to/app.exe --prefix my-app --with-printer pdf

# Customize module printer mode (default | none | pdf | tcp | cups)
./local/bin/portconduit setup digitalzone-reportx --printer pdf

# Optional HTTP fallback server (127.0.0.1:65432)
./local/bin/portconduit serve
```

## Scope & relationship with PortCellar

PortConduit and **[PortCellar](https://github.com/dotcom07/PortCellar)** split macOS Wine tooling along two distinct workflows:

| Project | Focus |
| --- | --- |
| **[PortCellar](https://github.com/dotcom07/PortCellar)** | Windows **games** on macOS — DXMT / D3DMetal graphics translation, PC game stores (Steam, Battle.net, etc.), and the game compatibility catalog. |
| **PortConduit** *(this repo)* | **General Windows EXEs & browser bridges** — Chrome Native Messaging and localhost HTTP/URI bridges connecting macOS browsers to Windows helper apps and viewers running under Wine. |

### Planned shared core (future work)

Both repositories are currently independent with no software coupling yet. As both projects mature, the planned direction is to extract shared Rust `crates/` covering:

- Wine runtime download and integrity verification
- Wine prefix lifecycle management (creation, isolation, recovery, cleanup)
- Declarative registry and COM/OCX rule application

Until that extraction happens, PortCellar and PortConduit remain decoupled at the code level.

## Safety notes

- A Wine prefix is not a security sandbox; run only trusted installers and viewers.
- Keep private installers, runtimes, tokens, certificates, and logs in ignored local state (`local/`, `.state/`, `*.log`, `last_param.txt`). Never commit personal certificate URLs or tokens.

---

PortConduit is available under [MIT or Apache 2.0](LICENSE). It does not include Windows installers, personal certificates, or proprietary CrossOver components. See [third-party notices](THIRD_PARTY_NOTICES.md).
