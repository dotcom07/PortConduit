use portconduit::{
    bridge::{BridgeConfig, serve_http},
    manifest::{ModuleManifest, discover_modules, load_module},
    native_host::{
        NativeHostRouter, OFFICIAL_EXTENSION_ID, install_native_host, is_extension_connected,
        is_native_host_installed, run_native_host, uninstall_native_host,
    },
    patch::{
        InstallMode, PrinterSetupChoice, configure_printer_for_prefix, install_generic_exe,
        install_module, setup_module,
    },
    paths::{default_prefix_for, default_runtime_root, default_state_root},
    prefix::{
        delete_container, ensure_prefix, list_containers, open_container_in_finder,
        run_exe_foreground,
    },
    printer::{
        DEFAULT_PDF_PRINTER_NAME, DEFAULT_TCP_PRINTER_NAME, PrintSinkConfig, PrintSinkMode,
        build_pipe_port_command, install_wine_printer, list_cups_printers, list_printers,
        list_wine_printer_names, run_print_sink,
    },
    runtime::{
        OFFICIAL_MACOS_GS_PKG_PAGE, detect_brew, detect_gs, detect_wine, install_gs,
        install_runtime,
    },
    update::{UpdateOptions, check_for_updates, current_version, execute_update, stage_update},
};
use serde_json::json;
use std::{env, path::PathBuf, process::ExitCode};

fn print_usage() {
    println!(
        "\
PortConduit — macOS Wine container runner, printer bridge & browser bridge

USAGE:
  portconduit <COMMAND> [OPTIONS]

COMMANDS:
  container list [--json]
      List managed virtual Windows containers (drive_c folders) and their printers.

  container create <name> [--printer none|pdf|tcp|cups] [--cups-printer <name>] [--wine <path>]
      Create a new virtual Windows container (isolated Wine prefix).

  container open <name>
      Open a container's virtual Windows drive_c folder in macOS Finder.

  container delete <name> --confirm
      Delete a virtual Windows container.

  install <installer.exe> [--prefix <name-or-path>] [--module <id> | --no-module]
          [--interactive | --silent] [--printer default|none|pdf|tcp|cups]
          [--target 127.0.0.1:9100] [--cups-printer <name>] [--out-dir <dir>] [--wine <path>]
      Install a user-downloaded Windows installer into a virtual Windows container.
      Defaults to --interactive (shows normal Windows installer wizard).
      Auto-matches a unique installer filename only for a new prefix.
      Use --module <id> for a specific module or --no-module for a generic install.

  setup <module-id> [installer.exe] [--silent | --interactive]
        [--printer default|none|pdf|tcp|cups] [--target 127.0.0.1:9100]
        [--cups-printer <name>] [--out-dir <dir>] [--wine <path>] [--prefix <path>]
      Rebuild a module prefix, deleting its prior contents (defaults to --silent).

  modules list [--modules-dir <dir>] [--json]
      List available declarative modules (modules/*/module.toml) and their capabilities.

  modules inspect <module-id> [--modules-dir <dir>]
      Print a module's installer, patches, bridge protocol, and printer defaults.

  runtime install [--version <tag>] [--dir <path>]
      Download and SHA-256 verify the open-source WineCX 26.3.0 runtime.

  runtime install-pdf [--url <tarball-url>] [--sha256 <hex>] [--dir <path>] [--force]
      Install Ghostscript (`gs`) for PDF auto-save and macOS CUPS printing
      (via standalone archive URL, Homebrew if present, or official macOS .pkg guidance).

  runtime status [--wine <path>] [--json]
      Print active Wine binary, Ghostscript PDF engine status, state paths, and modules.

  run <path-to.exe> [--prefix <name-or-path>] [--with-printer pdf|tcp|cups]
      [--target 127.0.0.1:9100] [--cups-printer <name>] [--dll-overrides <spec>]
      [--wine <path>] [-- <exe-args>...]
      Run any general Windows executable (with or without a virtual/CUPS/TCP printer).

  printer install [--mode pdf|tcp|cups] [--name <printer>] [--prefix <name-or-path>]
                  [--target 127.0.0.1:9100] [--cups-printer <name>] [--out-dir <dir>]
                  [--open] [--no-default] [--binary <path>] [--wine <path>]
      Attach a Wine PostScript printer (PDF, EXE-to-EXE TCP, or macOS CUPS) to a container.

  printer list [--prefix <name-or-path>] [--json]
      List macOS CUPS printers and registered Wine printers in a container.

  serve [--module digitalzone-reportx] [--port 65432] [--host 127.0.0.1]
        [--wine <path>] [--prefix <path>] [--debug]
      Run the localhost HTTP browser bridge fallback.

  native-host [--module digitalzone-reportx] [--wine <path>] [--prefix <path>] [--debug]
      Run the Chrome Native Messaging stdio host (invoked on demand by Chrome).

  native-host install [--extension-id <32-char-id>] [--binary <path>]
      Register org.portconduit.bridge for Chrome/Edge/Brave/Arc/Whale.
      Defaults to the published Chrome Web Store ID (ccocdilknjamilicicfelonicafkpjom).

  native-host uninstall
      Remove registered Native Messaging host manifests.

  update [--check | --stage | --confirm] [--json] [--force]
         [--include-prereleases | --stable-only] [--app-path <path>]
      Check for, stage, or install verified PortConduit.app updates from GitHub Releases.

  print-sink --mode pdf|tcp|cups [--out-dir <dir>] [--target <host:port>]
             [--printer <cups-name>] [--open] [--keep-ps]
      Internal stdin PostScript sink invoked by Wine localspl.so pipes.
"
    );
}

fn take_opt(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("Missing value after {flag}"))
}

fn resolve_prefix_arg(raw: &str) -> PathBuf {
    if raw.contains('/') || raw.starts_with('.') {
        PathBuf::from(raw)
    } else {
        default_prefix_for(raw)
    }
}

fn parse_printer_choice(
    mode: Option<&str>,
    out_dir: Option<PathBuf>,
    tcp_target: String,
    cups_printer: Option<String>,
) -> Result<PrinterSetupChoice, String> {
    match mode {
        None | Some("default") => Ok(PrinterSetupChoice::ModuleDefault),
        Some("none") => Ok(PrinterSetupChoice::None),
        Some("pdf") => Ok(PrinterSetupChoice::Pdf {
            out_dir,
            open: true,
        }),
        Some("tcp") => Ok(PrinterSetupChoice::Tcp { target: tcp_target }),
        Some("cups") => {
            let p = cups_printer.ok_or_else(|| {
                "--cups-printer <name> is required for --printer cups".to_string()
            })?;
            Ok(PrinterSetupChoice::Cups { printer: p })
        }
        Some(other) => Err(format!(
            "Invalid --printer `{other}` (expected default, none, pdf, tcp, or cups)"
        )),
    }
}

fn build_bridge_config(args: &[String], default_host: &str) -> Result<BridgeConfig, String> {
    let mut module_id = "digitalzone-reportx".to_string();
    let mut host = default_host.to_string();
    let mut port_opt: Option<u16> = env::var("REPORTX_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok());
    let mut wine_opt: Option<PathBuf> = None;
    let mut prefix_opt: Option<PathBuf> = None;
    let mut sso_etc_opt: Option<u16> = env::var("REPORTX_SSO_ETC_CODE")
        .ok()
        .and_then(|s| s.parse::<u16>().ok());
    let mut debug = env::var("REPORTX_DEBUG").is_ok_and(|v| v == "1");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--module" => module_id = take_opt(args, &mut i, "--module")?,
            "--host" => host = take_opt(args, &mut i, "--host")?,
            "--port" => {
                let raw = take_opt(args, &mut i, "--port")?;
                port_opt = Some(
                    raw.parse::<u16>()
                        .map_err(|_| format!("Invalid port: {raw}"))?,
                );
            }
            "--wine" => wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?)),
            "--prefix" => {
                prefix_opt = Some(resolve_prefix_arg(&take_opt(args, &mut i, "--prefix")?))
            }
            "--sso-etc-code" => {
                let raw = take_opt(args, &mut i, "--sso-etc-code")?;
                sso_etc_opt = Some(
                    raw.parse::<u16>()
                        .map_err(|_| format!("Invalid status code: {raw}"))?,
                );
            }
            "--debug" => debug = true,
            other if other.starts_with('-') => {
                return Err(format!("Unknown option: {other}"));
            }
            _ => {}
        }
        i += 1;
    }

    let module = load_module(&module_id, None)?;
    let port = port_opt
        .or_else(|| module.bridge.as_ref().map(|b| b.default_port))
        .unwrap_or(65432);
    let sso_etc_code = sso_etc_opt
        .or_else(|| module.bridge.as_ref().map(|b| b.sso_etc_status))
        .unwrap_or(401);
    let runtime = detect_wine(wine_opt.as_deref())?;
    let prefix = prefix_opt.unwrap_or_else(|| default_prefix_for(&module.id));
    let state_dir = default_state_root();

    Ok(BridgeConfig {
        host,
        port,
        runtime,
        prefix,
        state_dir,
        module,
        sso_etc_code,
        debug,
    })
}

fn match_installer(
    modules: Vec<ModuleManifest>,
    filename: &str,
) -> Result<Option<ModuleManifest>, String> {
    let mut matches = modules.into_iter().filter(|m| {
        m.installer
            .as_ref()
            .is_some_and(|i| i.filename.eq_ignore_ascii_case(filename))
    });
    let Some(first) = matches.next() else {
        return Ok(None);
    };
    if let Some(other) = matches.next() {
        return Err(format!(
            "Multiple modules match `{filename}` (including {} and {}). Choose --module <id> or --no-module.",
            first.id, other.id
        ));
    }
    Ok(Some(first))
}

fn dispatch(args: &[String]) -> Result<i32, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return Ok(0);
    }

    match args[0].as_str() {
        "container" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let json_out = args[2..].iter().any(|a| a == "--json");
                    let containers = list_containers(&default_state_root());
                    if json_out {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&containers)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else if containers.is_empty() {
                        println!(
                            "No virtual Windows containers yet. Run `portconduit container create <name>`."
                        );
                    } else {
                        for c in containers {
                            let status = if c.initialized { "ready" } else { "uninit" };
                            let prn = if c.printers.is_empty() {
                                "no printers".to_string()
                            } else {
                                c.printers.join(", ")
                            };
                            println!("{:<22} [{:<6}]  {}  ({})", c.name, status, c.drive_c, prn);
                        }
                    }
                    Ok(0)
                }
                "create" => {
                    let name = args
                        .get(2)
                        .map(String::as_str)
                        .ok_or_else(|| "Usage: portconduit container create <name> [--printer none|pdf|tcp|cups]".to_string())?;
                    let mut wine_opt: Option<PathBuf> = None;
                    let mut printer_mode: Option<String> = None;
                    let mut tcp_target = "127.0.0.1:9100".to_string();
                    let mut cups_printer: Option<String> = None;
                    let mut out_dir: Option<PathBuf> = None;
                    let mut i = 3;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--wine" => {
                                wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?))
                            }
                            "--printer" => {
                                printer_mode = Some(take_opt(args, &mut i, "--printer")?)
                            }
                            "--target" => tcp_target = take_opt(args, &mut i, "--target")?,
                            "--cups-printer" => {
                                cups_printer = Some(take_opt(args, &mut i, "--cups-printer")?)
                            }
                            "--out-dir" => {
                                out_dir = Some(PathBuf::from(take_opt(args, &mut i, "--out-dir")?))
                            }
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    let runtime = detect_wine(wine_opt.as_deref())?;
                    let prefix = resolve_prefix_arg(name);
                    ensure_prefix(&runtime, &prefix)?;
                    let choice = parse_printer_choice(
                        printer_mode.as_deref(),
                        out_dir,
                        tcp_target,
                        cups_printer,
                    )?;
                    configure_printer_for_prefix(&runtime, &prefix, None, choice)?;
                    println!("Container ready: {}", prefix.join("drive_c").display());
                    Ok(0)
                }
                "open" => {
                    let name = args
                        .get(2)
                        .map(String::as_str)
                        .ok_or_else(|| "Usage: portconduit container open <name>".to_string())?;
                    open_container_in_finder(&resolve_prefix_arg(name))?;
                    Ok(0)
                }
                "delete" => {
                    let name = args.get(2).map(String::as_str).ok_or_else(|| {
                        "Usage: portconduit container delete <name> --confirm".to_string()
                    })?;
                    if !args[3..].iter().any(|a| a == "--confirm") {
                        return Err(format!(
                            "Refusing to delete container `{name}` without `--confirm`."
                        ));
                    }
                    let prefix = resolve_prefix_arg(name);
                    delete_container(&prefix)?;
                    println!("Deleted container: {}", prefix.display());
                    Ok(0)
                }
                other => Err(format!("Unknown container subcommand: {other}")),
            }
        }
        "install" => {
            let mut installer: Option<PathBuf> = None;
            let mut prefix_arg: Option<String> = None;
            let mut module_opt: Option<String> = None;
            let mut no_module = false;
            let mut install_mode = InstallMode::Interactive;
            let mut printer_mode: Option<String> = None;
            let mut tcp_target = "127.0.0.1:9100".to_string();
            let mut cups_printer: Option<String> = None;
            let mut out_dir: Option<PathBuf> = None;
            let mut wine_opt: Option<PathBuf> = None;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--prefix" => prefix_arg = Some(take_opt(args, &mut i, "--prefix")?),
                    "--module" => module_opt = Some(take_opt(args, &mut i, "--module")?),
                    "--no-module" => no_module = true,
                    "--interactive" => install_mode = InstallMode::Interactive,
                    "--silent" => install_mode = InstallMode::Silent,
                    "--printer" => printer_mode = Some(take_opt(args, &mut i, "--printer")?),
                    "--target" => tcp_target = take_opt(args, &mut i, "--target")?,
                    "--cups-printer" => {
                        cups_printer = Some(take_opt(args, &mut i, "--cups-printer")?)
                    }
                    "--out-dir" => {
                        out_dir = Some(PathBuf::from(take_opt(args, &mut i, "--out-dir")?))
                    }
                    "--wine" => wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?)),
                    other if other.starts_with('-') => {
                        return Err(format!("Unknown option: {other}"));
                    }
                    pos if installer.is_none() => installer = Some(PathBuf::from(pos)),
                    other => return Err(format!("Unexpected argument: {other}")),
                }
                i += 1;
            }

            let installer_path = installer.ok_or_else(|| {
                "Usage: portconduit install <installer.exe> [--prefix <name>] [--interactive | --silent]".to_string()
            })?;
            if module_opt.is_some() && no_module {
                return Err("Choose either --module or --no-module".into());
            }
            let printer_choice =
                parse_printer_choice(printer_mode.as_deref(), out_dir, tcp_target, cups_printer)?;

            // Auto-match a declarative module by installer filename unless --no-module is set
            let matched_module = if let Some(mid) = module_opt {
                Some(load_module(&mid, None)?)
            } else if !no_module {
                let filename = installer_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                match_installer(discover_modules(None)?, filename)?
            } else {
                None
            };

            let runtime = detect_wine(wine_opt.as_deref())?;
            if let Some(manifest) = matched_module {
                let prefix = prefix_arg
                    .as_deref()
                    .map(resolve_prefix_arg)
                    .unwrap_or_else(|| default_prefix_for(&manifest.id));
                install_module(
                    &manifest,
                    &runtime,
                    &prefix,
                    Some(&installer_path),
                    install_mode,
                    printer_choice,
                )?;
            } else {
                let default_name = installer_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "default".to_string());
                let prefix = prefix_arg
                    .as_deref()
                    .map(resolve_prefix_arg)
                    .unwrap_or_else(|| default_prefix_for(&default_name));
                install_generic_exe(
                    &runtime,
                    &prefix,
                    &installer_path,
                    install_mode,
                    printer_choice,
                )?;
            }
            Ok(0)
        }
        "modules" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let mut dir_opt: Option<PathBuf> = None;
                    let mut json_out = false;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--modules-dir" => {
                                dir_opt =
                                    Some(PathBuf::from(take_opt(args, &mut i, "--modules-dir")?))
                            }
                            "--json" => json_out = true,
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    let mods = discover_modules(dir_opt.as_deref())?;
                    if json_out {
                        let items: Vec<_> = mods
                            .iter()
                            .map(|m| {
                                let prefix = default_prefix_for(&m.id);
                                json!({
                                    "id": m.id,
                                    "name": m.name,
                                    "description": m.description,
                                    "installed": m.is_installed(&prefix),
                                    "prefix": prefix.to_string_lossy(),
                                    "executable": m.executable_path(&prefix).to_string_lossy(),
                                    "installer_filename": m.installer.as_ref().map(|i| &i.filename),
                                    "capabilities": m.summary_capabilities(),
                                    "has_bridge": m.bridge.is_some(),
                                    "recommended_printer": m.printer.as_ref().map(|p| &p.recommended),
                                    "patch_count": m.patches.len(),
                                })
                            })
                            .collect();
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&items)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else {
                        for m in mods {
                            let prefix = default_prefix_for(&m.id);
                            let status = if m.is_installed(&prefix) {
                                "installed"
                            } else {
                                "not-installed"
                            };
                            println!(
                                "{:<22} [{:<13}]  {}  ({})",
                                m.id,
                                status,
                                m.name,
                                m.summary_capabilities()
                            );
                        }
                    }
                    Ok(0)
                }
                "inspect" => {
                    let id = args.get(2).map(String::as_str).ok_or_else(|| {
                        "Usage: portconduit modules inspect <module-id>".to_string()
                    })?;
                    let mut dir_opt: Option<PathBuf> = None;
                    let mut i = 3;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--modules-dir" => {
                                dir_opt =
                                    Some(PathBuf::from(take_opt(args, &mut i, "--modules-dir")?))
                            }
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    let m = load_module(id, dir_opt.as_deref())?;
                    let prefix = default_prefix_for(&m.id);
                    println!("id:           {}", m.id);
                    println!("name:         {}", m.name);
                    println!("description:  {}", m.description);
                    println!(
                        "installed:    {} ({})",
                        m.is_installed(&prefix),
                        m.executable_path(&prefix).display()
                    );
                    println!("capabilities: {}", m.summary_capabilities());
                    if let Some(inst) = &m.installer {
                        println!("installer:    {} ({})", inst.filename, inst.kind);
                    }
                    if let Some(b) = &m.bridge {
                        println!(
                            "bridge:       {} (port={}, schemes={:?})",
                            b.protocol, b.default_port, b.allowed_schemes
                        );
                    }
                    if let Some(p) = &m.printer {
                        println!(
                            "printer:      recommended={} paper={}",
                            p.recommended, p.paper_size
                        );
                    }
                    println!("patches:      {}", m.patches.len());
                    for (idx, p) in m.patches.iter().enumerate() {
                        println!("  [{}] {:?}", idx + 1, p);
                    }
                    Ok(0)
                }
                other => Err(format!("Unknown modules subcommand: {other}")),
            }
        }
        "runtime" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("status");
            match sub {
                "install" => {
                    let mut version: Option<String> = None;
                    let mut dir: Option<PathBuf> = None;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--version" => version = Some(take_opt(args, &mut i, "--version")?),
                            "--dir" => dir = Some(PathBuf::from(take_opt(args, &mut i, "--dir")?)),
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    install_runtime(version.as_deref(), dir.as_deref())?;
                    Ok(0)
                }
                "install-pdf" => {
                    let mut url: Option<String> = None;
                    let mut sha256: Option<String> = None;
                    let mut dir: Option<PathBuf> = None;
                    let mut force = false;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--url" => url = Some(take_opt(args, &mut i, "--url")?),
                            "--sha256" => sha256 = Some(take_opt(args, &mut i, "--sha256")?),
                            "--dir" => dir = Some(PathBuf::from(take_opt(args, &mut i, "--dir")?)),
                            "--force" => force = true,
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    install_gs(url.as_deref(), sha256.as_deref(), dir.as_deref(), force)?;
                    Ok(0)
                }
                "status" => {
                    let mut wine_opt: Option<PathBuf> = None;
                    let mut json_out = false;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--wine" => {
                                wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?))
                            }
                            "--json" => json_out = true,
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    let state = default_state_root();
                    let rt_root = default_runtime_root();
                    let wine_res = detect_wine(wine_opt.as_deref());
                    let gs_opt = detect_gs();
                    let brew_opt = detect_brew();
                    let native_host_ok = is_native_host_installed();
                    let extension_ok = is_extension_connected(&state);
                    if json_out {
                        let out = json!({
                            "state_root": state.to_string_lossy(),
                            "runtime_root": rt_root.to_string_lossy(),
                            "wine_installed": wine_res.is_ok(),
                            "wine_bin": wine_res.as_ref().ok().map(|r| r.wine_bin.to_string_lossy().into_owned()),
                            "gs_installed": gs_opt.is_some(),
                            "gs_bin": gs_opt.as_ref().map(|p| p.to_string_lossy().into_owned()),
                            "brew_available": brew_opt.is_some(),
                            "gs_pkg_url": OFFICIAL_MACOS_GS_PKG_PAGE,
                            "native_host_installed": native_host_ok,
                            "extension_connected": extension_ok,
                        });
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&out)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else {
                        println!("state_root:   {}", state.display());
                        println!("runtime_root: {}", rt_root.display());
                        match wine_res {
                            Ok(rt) => println!("wine_bin:     {}", rt.wine_bin.display()),
                            Err(e) => println!("wine_bin:     <missing> ({e})"),
                        }
                        match gs_opt {
                            Some(gs) => println!("gs_bin:       {}", gs.display()),
                            None => println!(
                                "gs_bin:       <missing> (run `portconduit runtime install-pdf` or install .pkg from {OFFICIAL_MACOS_GS_PKG_PAGE})"
                            ),
                        }
                        if let Ok(mods) = discover_modules(None) {
                            for m in mods {
                                let prefix = default_prefix_for(&m.id);
                                println!(
                                    "module/{}: ready={} ({})",
                                    m.id,
                                    m.is_installed(&prefix),
                                    prefix.display()
                                );
                            }
                        }
                    }
                    Ok(0)
                }
                other => Err(format!("Unknown runtime subcommand: {other}")),
            }
        }
        "setup" => {
            let module_id = args.get(1).map(String::as_str).ok_or_else(|| {
                "Specify a module ID, e.g. `portconduit setup digitalzone-reportx`".to_string()
            })?;
            let manifest = load_module(module_id, None)?;

            let mut installer: Option<PathBuf> = None;
            let mut wine_opt: Option<PathBuf> = None;
            let mut prefix_opt: Option<PathBuf> = None;
            let mut install_mode = InstallMode::Silent;
            let mut printer_mode: Option<String> = None;
            let mut tcp_target = "127.0.0.1:9100".to_string();
            let mut cups_printer: Option<String> = None;
            let mut out_dir: Option<PathBuf> = None;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--wine" => wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?)),
                    "--prefix" => {
                        prefix_opt = Some(resolve_prefix_arg(&take_opt(args, &mut i, "--prefix")?))
                    }
                    "--interactive" => install_mode = InstallMode::Interactive,
                    "--silent" => install_mode = InstallMode::Silent,
                    "--printer" => printer_mode = Some(take_opt(args, &mut i, "--printer")?),
                    "--target" => tcp_target = take_opt(args, &mut i, "--target")?,
                    "--cups-printer" => {
                        cups_printer = Some(take_opt(args, &mut i, "--cups-printer")?)
                    }
                    "--out-dir" => {
                        out_dir = Some(PathBuf::from(take_opt(args, &mut i, "--out-dir")?))
                    }
                    other if other.starts_with('-') => {
                        return Err(format!("Unknown option: {other}"));
                    }
                    pos => installer = Some(PathBuf::from(pos)),
                }
                i += 1;
            }

            let printer_choice =
                parse_printer_choice(printer_mode.as_deref(), out_dir, tcp_target, cups_printer)?;
            let runtime = detect_wine(wine_opt.as_deref())?;
            let prefix = prefix_opt.unwrap_or_else(|| default_prefix_for(&manifest.id));
            setup_module(
                &manifest,
                &runtime,
                &prefix,
                installer.as_deref(),
                install_mode,
                printer_choice,
            )?;
            Ok(0)
        }
        "serve" => {
            let cfg = build_bridge_config(&args[1..], "127.0.0.1")?;
            serve_http(cfg)?;
            Ok(0)
        }
        "launch-bridge" => {
            let mut module_id = "digitalzone-reportx".to_string();
            let mut param_file: Option<PathBuf> = None;
            let mut wine_opt: Option<PathBuf> = None;
            let mut prefix_opt: Option<PathBuf> = None;
            let mut state_opt: Option<PathBuf> = None;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--module" => module_id = take_opt(args, &mut i, "--module")?,
                    "--param-file" => {
                        param_file = Some(PathBuf::from(take_opt(args, &mut i, "--param-file")?))
                    }
                    "--wine" => wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?)),
                    "--prefix" => {
                        prefix_opt = Some(resolve_prefix_arg(&take_opt(args, &mut i, "--prefix")?))
                    }
                    "--state-dir" => {
                        state_opt = Some(PathBuf::from(take_opt(args, &mut i, "--state-dir")?))
                    }
                    other if other.starts_with("-psn_") => {}
                    other => return Err(format!("Unknown option: {other}")),
                }
                i += 1;
            }

            let pfile =
                param_file.ok_or_else(|| "Missing --param-file for launch-bridge".to_string())?;
            let param = std::fs::read_to_string(&pfile).map_err(|e| {
                format!("Failed reading launch param file {}: {e}", pfile.display())
            })?;
            let _ = std::fs::remove_file(&pfile);

            let module = load_module(&module_id, None)?;
            let runtime = detect_wine(wine_opt.as_deref())?;
            let prefix = prefix_opt.unwrap_or_else(|| default_prefix_for(&module.id));
            let state_dir = state_opt.unwrap_or_else(default_state_root);
            let port = module
                .bridge
                .as_ref()
                .map(|b| b.default_port)
                .unwrap_or(65432);
            let sso_etc_code = module
                .bridge
                .as_ref()
                .map(|b| b.sso_etc_status)
                .unwrap_or(401);

            let cfg = BridgeConfig {
                host: "127.0.0.1".into(),
                port,
                runtime,
                prefix,
                state_dir,
                module,
                sso_etc_code,
                debug: false,
            };
            cfg.launch_direct_with_param(&param)?;
            Ok(0)
        }
        "native-host" => match args.get(1).map(String::as_str) {
            Some("install") => {
                let mut ext_ids = Vec::new();
                let mut bin_opt: Option<PathBuf> = None;
                let mut i = 2;
                while i < args.len() {
                    match args[i].as_str() {
                        "--extension-id" => ext_ids.push(take_opt(args, &mut i, "--extension-id")?),
                        "--binary" => {
                            bin_opt = Some(PathBuf::from(take_opt(args, &mut i, "--binary")?))
                        }
                        other => return Err(format!("Unknown option: {other}")),
                    }
                    i += 1;
                }
                let binary = match bin_opt {
                    Some(b) => b,
                    None => env::current_exe()
                        .map_err(|e| format!("Failed resolving current executable path: {e}"))?,
                };
                let state = default_state_root();
                let written = install_native_host(&ext_ids, &binary, &state)?;
                let registered_ids = if ext_ids.is_empty() {
                    vec![OFFICIAL_EXTENSION_ID.to_string()]
                } else {
                    ext_ids
                };
                println!(
                    "Allowed Chrome extension ID(s): {}",
                    registered_ids.join(", ")
                );
                for path in written {
                    println!("Installed Native Messaging manifest: {}", path.display());
                }
                Ok(0)
            }
            Some("uninstall") => {
                let removed = uninstall_native_host(&default_state_root());
                if removed.is_empty() {
                    println!("No Native Messaging manifests found.");
                } else {
                    for path in removed {
                        println!("Removed: {}", path.display());
                    }
                }
                Ok(0)
            }
            _ => {
                let mut module_opt: Option<String> = None;
                let mut wine_opt: Option<PathBuf> = None;
                let mut prefix_opt: Option<PathBuf> = None;
                let mut debug = env::var("REPORTX_DEBUG").is_ok_and(|v| v == "1");
                let mut i = 1;
                while i < args.len() {
                    match args[i].as_str() {
                        "--module" => module_opt = Some(take_opt(args, &mut i, "--module")?),
                        "--wine" => {
                            wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?))
                        }
                        "--prefix" => {
                            prefix_opt =
                                Some(resolve_prefix_arg(&take_opt(args, &mut i, "--prefix")?))
                        }
                        "--debug" => debug = true,
                        other if other.starts_with('-') => {
                            return Err(format!("Unknown option: {other}"));
                        }
                        _ => {}
                    }
                    i += 1;
                }
                let modules = match module_opt {
                    Some(id) => vec![load_module(&id, None)?],
                    None => discover_modules(None)?,
                };
                let runtime = detect_wine(wine_opt.as_deref()).ok();
                let router = NativeHostRouter::from_modules(
                    modules,
                    runtime,
                    default_state_root(),
                    prefix_opt.as_deref(),
                    debug,
                );
                run_native_host(&router)?;
                Ok(0)
            }
        },
        "printer" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let mut prefix_opt: Option<PathBuf> = None;
                    let mut json_out = false;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--prefix" => {
                                prefix_opt =
                                    Some(resolve_prefix_arg(&take_opt(args, &mut i, "--prefix")?))
                            }
                            "--json" => json_out = true,
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }
                    let prefix =
                        prefix_opt.unwrap_or_else(|| default_prefix_for("digitalzone-reportx"));
                    if json_out {
                        let cups = list_cups_printers();
                        let cups_names: Vec<String> = cups.iter().map(|p| p.name.clone()).collect();
                        let out = json!({
                            "prefix": prefix.to_string_lossy(),
                            "cups_printers": cups_names,
                            "cups_printer_details": cups,
                            "wine_printers": list_wine_printer_names(&prefix),
                        });
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&out)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else {
                        list_printers(&prefix);
                    }
                    Ok(0)
                }
                "install" => {
                    let mut mode = PrintSinkMode::Pdf;
                    let mut name_opt: Option<String> = None;
                    let mut prefix_opt: Option<PathBuf> = None;
                    let mut wine_opt: Option<PathBuf> = None;
                    let mut bin_opt: Option<PathBuf> = None;
                    let mut out_dir: Option<PathBuf> = None;
                    let mut tcp_target: Option<String> = None;
                    let mut cups_printer: Option<String> = None;
                    let mut open_after = false;
                    let mut keep_ps = false;
                    let mut set_default = true;

                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--mode" => {
                                let m = take_opt(args, &mut i, "--mode")?;
                                mode = match m.as_str() {
                                    "pdf" => PrintSinkMode::Pdf,
                                    "tcp" => PrintSinkMode::Tcp,
                                    "cups" => PrintSinkMode::Cups,
                                    _ => {
                                        return Err(format!(
                                            "Invalid --mode `{m}` (expected pdf, tcp, or cups)"
                                        ));
                                    }
                                };
                            }
                            "--name" => name_opt = Some(take_opt(args, &mut i, "--name")?),
                            "--prefix" => {
                                prefix_opt =
                                    Some(resolve_prefix_arg(&take_opt(args, &mut i, "--prefix")?))
                            }
                            "--wine" => {
                                wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?))
                            }
                            "--binary" => {
                                bin_opt = Some(PathBuf::from(take_opt(args, &mut i, "--binary")?))
                            }
                            "--out-dir" => {
                                out_dir = Some(PathBuf::from(take_opt(args, &mut i, "--out-dir")?))
                            }
                            "--target" => tcp_target = Some(take_opt(args, &mut i, "--target")?),
                            "--cups-printer" => {
                                cups_printer = Some(take_opt(args, &mut i, "--cups-printer")?)
                            }
                            "--open" => open_after = true,
                            "--keep-ps" => keep_ps = true,
                            "--no-default" => set_default = false,
                            other => return Err(format!("Unknown option: {other}")),
                        }
                        i += 1;
                    }

                    let printer_name = name_opt.unwrap_or_else(|| match mode {
                        PrintSinkMode::Pdf => DEFAULT_PDF_PRINTER_NAME.to_string(),
                        PrintSinkMode::Tcp => DEFAULT_TCP_PRINTER_NAME.to_string(),
                        PrintSinkMode::Cups => cups_printer
                            .clone()
                            .unwrap_or_else(|| "HP LaserJet Pro M404".to_string()),
                    });
                    let sink_cfg = PrintSinkConfig {
                        mode,
                        out_dir,
                        tcp_target,
                        cups_printer,
                        open_after,
                        keep_ps,
                    };
                    let binary = match bin_opt {
                        Some(b) => b,
                        None => env::current_exe()
                            .map_err(|e| format!("Failed resolving executable path: {e}"))?,
                    };
                    let port_cmd = build_pipe_port_command(&binary, &sink_cfg)?;
                    let runtime = detect_wine(wine_opt.as_deref())?;
                    let prefix =
                        prefix_opt.unwrap_or_else(|| default_prefix_for("digitalzone-reportx"));
                    install_wine_printer(&runtime, &prefix, &printer_name, &port_cmd, set_default)?;
                    Ok(0)
                }
                other => Err(format!("Unknown printer subcommand: {other}")),
            }
        }
        "print-sink" => {
            let mut mode = PrintSinkMode::Pdf;
            let mut out_dir: Option<PathBuf> = None;
            let mut tcp_target: Option<String> = None;
            let mut cups_printer: Option<String> = None;
            let mut open_after = false;
            let mut keep_ps = false;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--mode" => {
                        let m = take_opt(args, &mut i, "--mode")?;
                        mode = match m.as_str() {
                            "pdf" => PrintSinkMode::Pdf,
                            "tcp" => PrintSinkMode::Tcp,
                            "cups" => PrintSinkMode::Cups,
                            _ => return Err(format!("Invalid --mode `{m}`")),
                        };
                    }
                    "--out-dir" => {
                        out_dir = Some(PathBuf::from(take_opt(args, &mut i, "--out-dir")?))
                    }
                    "--target" => tcp_target = Some(take_opt(args, &mut i, "--target")?),
                    "--printer" => cups_printer = Some(take_opt(args, &mut i, "--printer")?),
                    "--open" => open_after = true,
                    "--keep-ps" => keep_ps = true,
                    other => return Err(format!("Unknown option: {other}")),
                }
                i += 1;
            }
            let cfg = PrintSinkConfig {
                mode,
                out_dir,
                tcp_target,
                cups_printer,
                open_after,
                keep_ps,
            };
            run_print_sink(&cfg)?;
            Ok(0)
        }
        "run" => {
            let mut exe: Option<PathBuf> = None;
            let mut prefix_arg: Option<String> = None;
            let mut wine_opt: Option<PathBuf> = None;
            let mut dll_overrides: Option<String> = None;
            let mut with_printer: Option<String> = None;
            let mut tcp_target: Option<String> = None;
            let mut cups_printer: Option<String> = None;
            let mut exe_args: Vec<String> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--" {
                    exe_args.extend_from_slice(&args[i + 1..]);
                    break;
                }
                match args[i].as_str() {
                    "--prefix" => prefix_arg = Some(take_opt(args, &mut i, "--prefix")?),
                    "--wine" => wine_opt = Some(PathBuf::from(take_opt(args, &mut i, "--wine")?)),
                    "--dll-overrides" => {
                        dll_overrides = Some(take_opt(args, &mut i, "--dll-overrides")?)
                    }
                    "--with-printer" => {
                        with_printer = Some(take_opt(args, &mut i, "--with-printer")?)
                    }
                    "--target" => tcp_target = Some(take_opt(args, &mut i, "--target")?),
                    "--cups-printer" => {
                        cups_printer = Some(take_opt(args, &mut i, "--cups-printer")?)
                    }
                    other if other.starts_with('-') => {
                        return Err(format!("Unknown option: {other}"));
                    }
                    pos if exe.is_none() => exe = Some(PathBuf::from(pos)),
                    pos => exe_args.push(pos.to_string()),
                }
                i += 1;
            }
            let exe = exe.ok_or_else(|| {
                "Usage: portconduit run <path-to.exe> [--prefix <name>] [--with-printer pdf|tcp|cups] [-- args...]"
                    .to_string()
            })?;
            let runtime = detect_wine(wine_opt.as_deref())?;
            let prefix = match prefix_arg.as_deref() {
                Some(raw) => resolve_prefix_arg(raw),
                None => default_prefix_for("default"),
            };

            if let Some(pmode) = with_printer.as_deref() {
                let (mode, name) = match pmode {
                    "pdf" => (PrintSinkMode::Pdf, DEFAULT_PDF_PRINTER_NAME.to_string()),
                    "tcp" => (PrintSinkMode::Tcp, DEFAULT_TCP_PRINTER_NAME.to_string()),
                    "cups" => {
                        let p = cups_printer.clone().ok_or_else(|| {
                            "--cups-printer <name> required for --with-printer cups".to_string()
                        })?;
                        (PrintSinkMode::Cups, p)
                    }
                    other => return Err(format!("Invalid --with-printer `{other}`")),
                };
                let sink_cfg = PrintSinkConfig {
                    mode,
                    out_dir: None,
                    tcp_target,
                    cups_printer,
                    open_after: mode == PrintSinkMode::Pdf,
                    keep_ps: false,
                };
                let binary = env::current_exe()
                    .map_err(|e| format!("Failed resolving current executable path: {e}"))?;
                let port_cmd = build_pipe_port_command(&binary, &sink_cfg)?;
                install_wine_printer(&runtime, &prefix, &name, &port_cmd, true)?;
            }

            run_exe_foreground(&runtime, &prefix, &exe, &exe_args, dll_overrides.as_deref())
        }
        "update" => {
            let mut mode = "check";
            let mut json_out = false;
            let mut opts = UpdateOptions::default();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--check" => mode = "check",
                    "--stage" => mode = "stage",
                    "--confirm" => mode = "apply",
                    "--json" => json_out = true,
                    "--force" => opts.force = true,
                    "--include-prereleases" => opts.include_prereleases = true,
                    "--stable-only" => opts.include_prereleases = false,
                    "--app-path" => {
                        opts.app_path = Some(PathBuf::from(take_opt(args, &mut i, "--app-path")?))
                    }
                    other => return Err(format!("Unknown option: {other}")),
                }
                i += 1;
            }
            match mode {
                "check" => {
                    let check = check_for_updates(&opts)?;
                    if json_out {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&check)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else if check.update_available {
                        println!(
                            "Update available: {} -> {} ({})",
                            check.current_version, check.latest_tag, check.release_url
                        );
                    } else {
                        println!(
                            "PortConduit {} is up to date (latest: {}).",
                            check.current_version, check.latest_tag
                        );
                    }
                    Ok(0)
                }
                "stage" => {
                    let staged = stage_update(&opts)?;
                    if json_out {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&staged)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else {
                        println!(
                            "Staged verified update {} -> {}",
                            staged.check.latest_tag,
                            staged.staged_app.display()
                        );
                    }
                    Ok(0)
                }
                "apply" => {
                    let report = execute_update(&opts)?;
                    if json_out {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report)
                                .map_err(|e| format!("JSON encode error: {e}"))?
                        );
                    } else if report.status == "updated" {
                        println!(
                            "Updated PortConduit {} -> {} ({})",
                            report.previous_version, report.updated_version, report.tag
                        );
                    } else {
                        println!(
                            "PortConduit {} is already up to date (latest: {}).",
                            current_version(),
                            report.tag
                        );
                    }
                    Ok(0)
                }
                _ => unreachable!(),
            }
        }
        other => Err(format!(
            "Unknown command `{other}`. Run `portconduit --help`."
        )),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(code) => ExitCode::from((code & 0xFF) as u8),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
