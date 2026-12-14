# PortConduit Module Catalog

Each module describes one Windows app or edition. Check its README for the
exact workflow tested, known failures and setup instructions.

## Available modules

| Module | Target Software | Capabilities | Status |
| --- | --- | --- | --- |
| [digitalzone-reportx](digitalzone-reportx/README.md) | DigitalZone `ICT_REPORTX` (`REPORTX.exe`) | `bridge:digitalzone-sso`, `printer:pdf`, 3 patches (`nsis-extract`, `vc6-mfc42`, `regsvr32`) | Verified viewing & PDF printing on macOS Apple Silicon (`icert.yonsei.ac.kr`) |

## Adding a new module

Start with the [template](../docs/module-template/). It lives outside the catalog
so the example never appears as a supported app. From the repository root, copy
it to a new directory, change the ID to match the directory and add a table row
above linking to the new README. Use a separate ID if two editions need different
installers or fixes.

```sh
cp -R docs/module-template modules/my-viewer
# Edit both files before running these checks.
cargo run -- modules inspect my-viewer
cargo test --test modules
```

- Set `installer.filename` to a distinctive filename. Use `copy-exe` for a
  single portable file, `wine-exe` for a Windows installer or `inno-silent`
  for the Inno Setup flow. Obtain the file from the publisher.
- Set `app.executable` to the installed path under `drive_c/` with forward
  slashes. Keep the ID unique, including on case-insensitive filesystems.
- Omit printing and browser settings unless the app needs them.
  `[printer]` can recommend PDF or TCP. CUPS needs an explicit printer.
  `[bridge]` describes loopback routes. Check for overlapping hosts, ports
  and paths. A new protocol also needs a [request handler](../src/bridge.rs)
  and tests. A route alone does not implement a protocol.

The CLI matches installer filenames without regard to ASCII case. If the name
matches multiple modules, choose `install <file> --module <id>` or bypass the
catalog with `--no-module`. Module installs require a new prefix. The separate
`setup` command **deletes and rebuilds** its target prefix.

## Sharing a patch

Add one `[[patches]]` block per change in the app's manifest. Setup applies
them in order after installation. Explain the symptom, the smallest fix and
how to reproduce it in the module README. A registry override affects the
whole Wine container, so keep unrelated apps in separate containers.

| Step | Required fields | Effect |
| --- | --- | --- |
| `dll-override` | `dll`, `mode` | Persist a Wine DLL preference |
| `reg-keys` | `key`, `values` | Import named string values into a registry key |
| `regsvr32` | `dll` | Register an OCX or DLL. Add `verify_clsid` to check registration |
| `nsis-extract` | `source`, `target_dir`, `files` | Extract selected PE files from a supported NSIS installer |
| `vc6-mfc42` | `url`, `target_dir` | Extract MFC42 from the VC6 redistributable |

Keep file sources under `drive_c/`. Extraction targets accept a directory
there or `sys32`. Review download sources and licensing before proposing a
dependency. Keep binaries and local paths out of the repository.

When a fix requires a new reusable operation, extend [PatchStep](../src/manifest.rs)
and [its implementation](../src/patch.rs) with a synthetic regression test.
Keep app names, DLL choices and version-specific values in the module.
Follow the [reproduction and review steps](../CONTRIBUTING.md) before claiming a fix.
