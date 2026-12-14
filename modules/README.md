# PortConduit Module Catalog

Each module under `modules/<id>/` is defined declaratively by a `module.toml`
manifest that composes only the capabilities that application needs:

- **Plain EXE** — `[app]` only (no `[printer]`, no `[bridge]`, optional `[[patches]]`)
- **EXE + Printer** — `[app]` + `[printer]` (`pdf`, `cups`, or `tcp` EXE-to-EXE) + optional `[[patches]]`
- **EXE + Browser Bridge (+ Printer)** — `[app]` + `[bridge]` + optional `[printer]` + `[[patches]]`

## Available modules

| Module | Target Software | Capabilities | Status |
| --- | --- | --- | --- |
| [digitalzone-reportx](digitalzone-reportx/README.md) | DigitalZone `ICT_REPORTX` (`REPORTX.exe`) | `bridge:digitalzone-sso`, `printer:pdf`, 3 patches (`nsis-extract`, `vc6-mfc42`, `regsvr32`) | Verified viewing & PDF printing on macOS Apple Silicon (`icert.yonsei.ac.kr`) |

## Adding a new module

Create `modules/<your-id>/module.toml` and `modules/<your-id>/README.md`:

```toml
id = "example-tool"
name = "Example Windows Utility"
description = "Short description of what this tool does"

[installer]
kind = "copy-exe"            # or "inno-silent" or "wine-exe"
filename = "ExampleTool.exe"

[app]
executable = "drive_c/Example/ExampleTool.exe"
# dll_overrides = "mfc42=n,b"

# Optional: omit [printer] for apps that do not print
[printer]
recommended = "none"         # none | pdf | tcp | cups

# Optional: omit [bridge] for standalone EXEs without a browser protocol
# [bridge]
# protocol = "digitalzone-sso"

# Optional composable patches: nsis-extract, vc6-mfc42, regsvr32, reg-keys, dll-override
# [[patches]]
# kind = "dll-override"
# dll = "imm32"
# mode = "d"
```

Verify discovery and manifest parsing with:

```sh
./local/bin/portconduit modules list
./local/bin/portconduit modules inspect example-tool
```

> Module presence alone does not guarantee compatibility across every site or macOS/Wine version. Record observed behavior and limitations in the module's README.
