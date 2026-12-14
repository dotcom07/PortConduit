# Repository instructions

## Current state

This repository contains **PortConduit**, a macOS toolkit for running general
(non-gaming) Windows executables under Wine and bridging local browser-to-Wine
protocols. It currently provides:

- A native Rust binary (`portconduit`, `Cargo.toml` + `src/`) supporting:
  - Open-source WineCX runtime installation & SHA-256 verification (`runtime install`, `runtime status`)
  - Virtual Windows container (`drive_c`) management (`container list`, `create`, `open`, `delete`)
  - Generic Windows installer execution in both interactive wizard and unattended silent modes (`install <exe> --interactive | --silent`)
  - Declarative module catalog (`modules/*/module.toml`, `modules list`, `modules inspect`)
  - Pure-Rust DigitalZone `ICT_REPORTX` setup (`setup digitalzone-reportx` — NSIS Deflate & nested Microsoft CAB extraction with zero `7zz`/Homebrew dependency, supporting both `--interactive` and `--silent` modes)
  - Composable Wine virtual printer registration (`printer install`, `printer list`, `print-sink` in `pdf`, `cups`, and `tcp` modes)
  - Chrome Native Messaging stdio host (`native-host`, `native-host install`, `native-host uninstall`)
  - Localhost HTTP bridge fallback (`serve` on `127.0.0.1:65432`)
  - General Windows `.exe` execution (`run <exe>`)
- A SwiftUI macOS desktop app (`apps/PortConduit/`) and bundle build script (`script/build_app.sh` -> `local/dist/PortConduit.app`) wrapping the Rust CLI
- One-step setup script (`script/install.sh`) and standalone runtime installer (`script/install_runtime.sh`)
- A Chromium Manifest V3 browser extension (`extension/`) using Chrome Native Messaging with HTTP fallback
- Python static analysis and debugging helpers (`modules/digitalzone-reportx/debug/`)

Shared Rust `crates/` with sister project
[PortCellar](https://github.com/dotcom07/PortCellar) are planned future work,
not an implemented dependency. Do not describe proposed shared crates or
unverified portals as implemented features.

## Working rules

- Write first-party source, documentation, comments, examples, and diagnostics
  in English. Preserve required third-party copyright and license notices.
  Runtime paths, document titles, and user data must still support Unicode.
- Never commit personal information (names, student/account IDs, emails,
  certificate URLs or tokens), local volume paths, Windows binaries, or Wine
  prefixes. Keep all local installers, runtimes, prefixes, and debug logs inside
  ignored paths (`local/`, `.state/`).
- Do not quote, paraphrase, or cite proprietary compatibility databases or
  binaries. Express needed compatibility settings as code or configuration with
  a short functional reason based on our own observation.
- Separate hypotheses, observations, and compatibility claims. When adding a
  module, update both the module README and `modules/README.md`.
- Do not treat a Wine prefix as a security sandbox. Treat external installers,
  web payloads, and logs as untrusted inputs.
- Never present an unrun test or an old observation as a fresh verification.

## Verification

Before pushing or finishing a change, check:

- `cargo fmt --all -- --check`
- `cargo test --all-targets`
- `swift build --package-path apps/PortConduit`
- `python3 -m py_compile` on all Python scripts
- `bash -n` on all shell scripts
- `python3 -m json.tool extension/manifest.json` and `node --check` on
  `extension/*.js`
- `git status` and a search across tracked files to verify zero personal data,
  certificate tokens, or hardcoded machine-specific paths
