use crate::{
    manifest::{InstallerSpec, ModuleManifest, PatchStep},
    paths::{default_state_root, find_repo_root, home_dir},
    prefix::{configure_wine_cmd, ensure_prefix, kill_wineserver, sys32_dir, wait_wineserver},
    printer::{
        DEFAULT_PDF_PRINTER_NAME, DEFAULT_TCP_PRINTER_NAME, PrintSinkConfig, PrintSinkMode,
        build_pipe_port_command, install_wine_printer,
    },
    runtime::WineRuntime,
};
use flate2::read::DeflateDecoder;
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

const NSIS_MAGIC: &[u8] = b"\xef\xbe\xad\xdeNullsoftInst";
const CAB_MAGIC: &[u8] = b"MSCF\x00\x00\x00\x00";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// Launch the Windows installer wizard UI so the user clicks through Next/Install/Finish.
    Interactive,
    /// Pass unattended flags (e.g. Inno Setup `/VERYSILENT`) with no wizard dialogs.
    Silent,
}

#[derive(Debug, Clone)]
pub enum PrinterSetupChoice {
    ModuleDefault,
    None,
    Pdf {
        out_dir: Option<PathBuf>,
        open: bool,
    },
    Tcp {
        target: String,
    },
    Cups {
        printer: String,
    },
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn contains_utf16le_ascii_ci(data: &[u8], needle_lower: &str) -> bool {
    let pattern: Vec<u8> = needle_lower
        .bytes()
        .flat_map(|b| [b.to_ascii_lowercase(), 0])
        .collect();
    if pattern.is_empty() || data.len() < pattern.len() {
        return false;
    }
    data.windows(pattern.len()).any(|win| {
        win.chunks_exact(2)
            .zip(needle_lower.bytes())
            .all(|(pair, expected)| pair[1] == 0 && pair[0].to_ascii_lowercase() == expected)
    })
}

/// Pure-Rust NSIS-2 Deflate extractor for PE payloads (zero `7zz` required).
pub fn extract_nsis_pe_files(
    installer_bytes: &[u8],
    wanted: &[String],
) -> Result<HashMap<String, Vec<u8>>, String> {
    let magic_idx = find_subslice(installer_bytes, NSIS_MAGIC)
        .ok_or_else(|| "NSIS magic header not found in installer".to_string())?;
    if magic_idx < 4 || magic_idx + 24 > installer_bytes.len() {
        return Err("Truncated NSIS header".to_string());
    }

    let archive_size = u32::from_le_bytes(
        installer_bytes[magic_idx + 20..magic_idx + 24]
            .try_into()
            .unwrap(),
    ) as usize;
    let end = (magic_idx - 4)
        .saturating_add(archive_size)
        .min(installer_bytes.len());

    let mut pos = magic_idx + 24;
    let mut found: HashMap<String, Vec<u8>> = HashMap::new();

    while pos + 4 <= end {
        let raw_len = u32::from_le_bytes(installer_bytes[pos..pos + 4].try_into().unwrap());
        let compressed = (raw_len & 0x8000_0000) != 0;
        let clen = (raw_len & 0x7FFF_FFFF) as usize;
        pos += 4;
        if clen == 0 || pos + clen > installer_bytes.len() {
            break;
        }
        let chunk = &installer_bytes[pos..pos + clen];
        pos += clen;

        let decoded = if compressed {
            let mut dec = DeflateDecoder::new(chunk);
            let mut out = Vec::new();
            if dec.read_to_end(&mut out).is_err() {
                continue;
            }
            out
        } else {
            chunk.to_vec()
        };

        if decoded.len() < 2 || &decoded[..2] != b"MZ" {
            continue;
        }

        for target in wanted {
            if found.contains_key(target) {
                continue;
            }
            let lower = target.to_ascii_lowercase();
            let matched = contains_utf16le_ascii_ci(&decoded, &lower)
                || find_subslice(&decoded, target.as_bytes()).is_some();
            if matched {
                found.insert(target.clone(), decoded);
                break;
            }
        }
    }

    let missing: Vec<&str> = wanted
        .iter()
        .map(String::as_str)
        .filter(|name| !found.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Missing expected files from NSIS archive: {}",
            missing.join(", ")
        ));
    }
    Ok(found)
}

fn extract_from_embedded_cab(pe_bytes: &[u8], wanted_lower: &str) -> Result<Vec<u8>, String> {
    let mut search_from = 0usize;
    while let Some(rel) = find_subslice(&pe_bytes[search_from..], CAB_MAGIC) {
        let offset = search_from + rel;
        let cursor = Cursor::new(&pe_bytes[offset..]);
        if let Ok(mut cabinet) = cab::Cabinet::new(cursor) {
            let mut matched_name = None;
            for folder in cabinet.folder_entries() {
                for file in folder.file_entries() {
                    if file.name().to_ascii_lowercase() == wanted_lower {
                        matched_name = Some(file.name().to_string());
                        break;
                    }
                }
                if matched_name.is_some() {
                    break;
                }
            }
            if let Some(exact_name) = matched_name {
                let mut reader = cabinet
                    .read_file(&exact_name)
                    .map_err(|e| format!("Failed reading {exact_name} from CAB: {e}"))?;
                let mut out = Vec::new();
                reader
                    .read_to_end(&mut out)
                    .map_err(|e| format!("Failed decompressing {exact_name} from CAB: {e}"))?;
                return Ok(out);
            }
        }
        search_from = offset + 4;
    }
    Err(format!(
        "Could not find `{wanted_lower}` inside embedded CAB archive"
    ))
}

/// Pure-Rust extractor for `mfc42.dll` inside Microsoft's VC6 redistributable (zero `7zz`).
pub fn extract_mfc42_from_vc6(vc6_exe_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let vcredist = extract_from_embedded_cab(vc6_exe_bytes, "vcredist.exe")?;
    extract_from_embedded_cab(&vcredist, "mfc42.dll")
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating dir {}: {e}", parent.display()))?;
    }
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--retry",
            "2",
            "--progress-bar",
            "--output",
        ])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("Failed invoking curl: {e}"))?;
    if !status.success() {
        return Err(format!("curl failed ({status}) downloading {url}"));
    }
    Ok(())
}

fn resolve_target_dir(prefix: &Path, spec: &str) -> PathBuf {
    match spec {
        "sys32" => sys32_dir(prefix),
        rel => prefix.join(rel),
    }
}

fn reg_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn apply_reg_values(
    runtime: &WineRuntime,
    prefix: &Path,
    key: &str,
    values: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut reg = format!("Windows Registry Editor Version 5.00\r\n\r\n[{key}]\r\n");
    for (k, v) in values {
        reg.push_str(&format!("\"{}\"=\"{}\"\r\n", reg_escape(k), reg_escape(v)));
    }
    let tmp = env::temp_dir().join(format!("portconduit-patch-{}.reg", std::process::id()));
    fs::write(&tmp, reg).map_err(|e| format!("Failed writing temp reg file: {e}"))?;
    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    let status = cmd
        .arg("regedit")
        .arg(&tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Failed running wine regedit: {e}"))?;
    let _ = fs::remove_file(&tmp);
    if !status.success() {
        return Err(format!("wine regedit failed ({status})"));
    }
    wait_wineserver(runtime, prefix);
    Ok(())
}

fn locate_or_download_installer(
    spec: &InstallerSpec,
    explicit: Option<&Path>,
    deps_dir: &Path,
) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(format!("Installer not found: {}", p.display()));
    }

    let mut search = Vec::new();
    if let Some(repo) = find_repo_root() {
        search.push(repo.join("local").join(&spec.filename));
    }
    search.push(deps_dir.join(&spec.filename));
    if let Some(home) = home_dir() {
        search.push(home.join("Downloads").join(&spec.filename));
    }
    for cand in search {
        if cand.is_file() {
            return Ok(cand);
        }
    }

    let Some(url) = &spec.url else {
        return Err(format!(
            "Installer `{}` not found.\n\
             Download `{}` directly from your certificate portal (usually saved to ~/Downloads/{}), then run:\n\
               portconduit setup <module-id> ~/Downloads/{}",
            spec.filename, spec.filename, spec.filename, spec.filename
        ));
    };
    let dest = deps_dir.join(&spec.filename);
    println!("    Downloading {}...", spec.filename);
    download_file(url, &dest)?;
    Ok(dest)
}

fn run_installer(
    runtime: &WineRuntime,
    prefix: &Path,
    spec: &InstallerSpec,
    manifest: &ModuleManifest,
    explicit_installer: Option<&Path>,
    deps_dir: &Path,
    mode: InstallMode,
) -> Result<(), String> {
    let installer_path = locate_or_download_installer(spec, explicit_installer, deps_dir)?;
    println!(
        "    Installer: {} (mode={:?})",
        installer_path.display(),
        mode
    );

    match spec.kind.as_str() {
        "inno-silent" => {
            let temp_dir = prefix.join("drive_c/temp");
            fs::create_dir_all(&temp_dir)
                .map_err(|e| format!("Failed creating drive_c/temp: {e}"))?;
            let staged_name = &spec.filename;
            fs::copy(&installer_path, temp_dir.join(staged_name))
                .map_err(|e| format!("Failed staging installer: {e}"))?;
            let setup_log = temp_dir.join("setup.log");
            let stderr_log = temp_dir.join("installer_stderr.log");
            let max_attempts = match mode {
                InstallMode::Silent => 2,
                InstallMode::Interactive => 1,
            };
            let mut marker_seen = false;

            for attempt in 1..=max_attempts {
                let _ = fs::remove_file(&setup_log);
                let _ = fs::remove_file(&stderr_log);

                let mut cmd = Command::new(&runtime.wine_bin);
                configure_wine_cmd(&mut cmd, prefix);
                // Force en_US.UTF-8 for 32-bit Inno Setup stubs: running under LANG=ko_KR.UTF-8
                // triggers a deterministic page fault at 004061F2 in ICT_REPORTX_SETUP.exe.
                cmd.env("LANG", "en_US.UTF-8").env("LC_ALL", "en_US.UTF-8");
                cmd.arg(format!(r"C:\temp\{staged_name}"));
                match mode {
                    InstallMode::Silent => {
                        cmd.args([
                            "/VERYSILENT",
                            "/SUPPRESSMSGBOXES",
                            "/NORESTART",
                            r"/LOG=C:\temp\setup.log",
                        ]);
                    }
                    InstallMode::Interactive => {
                        // Show the real Windows installer wizard while still writing setup.log so we can
                        // cleanly stop hanging post-install helper drivers (e.g. ImageSaferInstaller).
                        cmd.args(["/NORESTART", r"/LOG=C:\temp\setup.log"]);
                    }
                }
                cmd.args(&spec.args);

                cmd.stdin(Stdio::null()).stdout(Stdio::null());
                if let Ok(err_file) = fs::File::create(&stderr_log) {
                    cmd.stderr(Stdio::from(err_file));
                } else {
                    cmd.stderr(Stdio::null());
                }

                let mut child = cmd
                    .spawn()
                    .map_err(|e| format!("Failed starting installer: {e}"))?;

                let max_wait_secs = match mode {
                    InstallMode::Interactive => 600,
                    InstallMode::Silent => 120,
                };
                marker_seen = false;
                for _ in 0..max_wait_secs {
                    if let Some(marker) = &spec.stop_log_marker
                        && let Ok(txt) = fs::read_to_string(&setup_log)
                        && txt.contains(marker.as_str())
                    {
                        marker_seen = true;
                        break;
                    }
                    if let Ok(Some(_)) = child.try_wait() {
                        break;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
                let _ = child.kill();
                let _ = child.wait();
                kill_wineserver(runtime, prefix);

                if manifest.is_installed(prefix) {
                    break;
                }
                if attempt < max_attempts {
                    eprintln!(
                        "    Installer attempt {attempt} did not complete (marker_seen={marker_seen}); retrying once..."
                    );
                }
            }

            if !manifest.is_installed(prefix) {
                let mut detail = String::new();
                if let Ok(txt) = fs::read_to_string(&setup_log) {
                    let tail: Vec<&str> = txt.lines().rev().take(8).collect();
                    if !tail.is_empty() {
                        let ordered: Vec<&str> = tail.into_iter().rev().collect();
                        detail.push_str(&format!("\nsetup.log tail:\n{}", ordered.join("\n")));
                    }
                }
                if let Ok(err_txt) = fs::read_to_string(&stderr_log) {
                    let trimmed = err_txt.trim();
                    if !trimmed.is_empty() {
                        detail.push_str(&format!("\nwine stderr:\n{trimmed}"));
                    }
                }
                let _ = fs::remove_dir_all(&temp_dir);
                return Err(format!(
                    "Installer did not produce {} (marker_seen={marker_seen}).{detail}",
                    manifest.executable_path(prefix).display()
                ));
            }

            let _ = fs::remove_dir_all(&temp_dir);
            Ok(())
        }
        "copy-exe" => {
            let dest = manifest.executable_path(prefix);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating app dir {}: {e}", parent.display()))?;
            }
            fs::copy(&installer_path, &dest)
                .map_err(|e| format!("Failed copying executable to {}: {e}", dest.display()))?;
            Ok(())
        }
        "wine-exe" => {
            let mut cmd = Command::new(&runtime.wine_bin);
            configure_wine_cmd(&mut cmd, prefix);
            cmd.arg(&installer_path).args(&spec.args);
            if mode == InstallMode::Silent && spec.args.is_empty() {
                cmd.arg("/S");
            }
            let status = cmd
                .status()
                .map_err(|e| format!("Failed running installer: {e}"))?;
            wait_wineserver(runtime, prefix);
            if !status.success() {
                return Err(format!("Installer exited with {status}"));
            }
            Ok(())
        }
        other => Err(format!(
            "Unsupported installer kind `{other}` in module.toml"
        )),
    }
}

fn apply_patch(
    runtime: &WineRuntime,
    prefix: &Path,
    patch: &PatchStep,
    deps_dir: &Path,
) -> Result<(), String> {
    match patch {
        PatchStep::NsisExtract {
            source,
            target_dir,
            files,
        } => {
            let src_path = prefix.join(source);
            let bytes = fs::read(&src_path)
                .map_err(|e| format!("Failed reading NSIS source {}: {e}", src_path.display()))?;
            let extracted = extract_nsis_pe_files(&bytes, files)?;
            let dest_dir = resolve_target_dir(prefix, target_dir);
            fs::create_dir_all(&dest_dir)
                .map_err(|e| format!("Failed creating {}: {e}", dest_dir.display()))?;
            for (name, data) in extracted {
                fs::write(dest_dir.join(&name), &data)
                    .map_err(|e| format!("Failed writing {name}: {e}"))?;
                println!("    [patch:nsis-extract] {name} ({} bytes)", data.len());
            }
            Ok(())
        }
        PatchStep::Vc6Mfc42 { url, target_dir } => {
            let vc6_path = deps_dir.join("VC6RedistSetup_deu.exe");
            if !vc6_path.is_file() {
                download_file(url, &vc6_path)?;
            }
            let bytes = fs::read(&vc6_path)
                .map_err(|e| format!("Failed reading {}: {e}", vc6_path.display()))?;
            let mfc42 = extract_mfc42_from_vc6(&bytes)?;
            let dest_dir = resolve_target_dir(prefix, target_dir);
            fs::create_dir_all(&dest_dir)
                .map_err(|e| format!("Failed creating {}: {e}", dest_dir.display()))?;
            fs::write(dest_dir.join("MFC42.DLL"), &mfc42)
                .map_err(|e| format!("Failed writing MFC42.DLL: {e}"))?;
            fs::write(dest_dir.join("mfc42.dll"), &mfc42)
                .map_err(|e| format!("Failed writing mfc42.dll: {e}"))?;
            println!("    [patch:vc6-mfc42] mfc42.dll ({} bytes)", mfc42.len());
            Ok(())
        }
        PatchStep::Regsvr32 { dll, verify_clsid } => {
            let mut cmd = Command::new(&runtime.wine_bin);
            configure_wine_cmd(&mut cmd, prefix);
            let mut child = cmd
                .args([r"C:\windows\syswow64\regsvr32.exe", "/s", dll])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Failed invoking regsvr32 for {dll}: {e}"))?;

            let system_reg = prefix.join("system.reg");
            for _ in 0..20 {
                if let Some(clsid) = verify_clsid
                    && let Ok(txt) = fs::read_to_string(&system_reg)
                    && txt
                        .to_ascii_uppercase()
                        .contains(&clsid.to_ascii_uppercase())
                {
                    break;
                }
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
            thread::sleep(Duration::from_secs(1));
            let _ = child.kill();
            let _ = child.wait();
            kill_wineserver(runtime, prefix);

            if let Some(clsid) = verify_clsid {
                let txt = fs::read_to_string(&system_reg)
                    .map_err(|e| format!("Failed reading {}: {e}", system_reg.display()))?;
                if !txt
                    .to_ascii_uppercase()
                    .contains(&clsid.to_ascii_uppercase())
                {
                    return Err(format!(
                        "CLSID {{{clsid}}} was not found in system.reg after regsvr32 {dll}"
                    ));
                }
                println!("    [patch:regsvr32] registered {dll} ({{{clsid}}})");
            } else {
                println!("    [patch:regsvr32] registered {dll}");
            }
            Ok(())
        }
        PatchStep::RegKeys { key, values } => {
            apply_reg_values(runtime, prefix, key, values)?;
            println!(
                "    [patch:reg-keys] applied {} values under {key}",
                values.len()
            );
            Ok(())
        }
        PatchStep::DllOverride { dll, mode } => {
            let mut map = BTreeMap::new();
            map.insert(dll.clone(), mode.clone());
            apply_reg_values(
                runtime,
                prefix,
                r"HKEY_CURRENT_USER\Software\Wine\DllOverrides",
                &map,
            )?;
            println!("    [patch:dll-override] {dll}={mode}");
            Ok(())
        }
    }
}

pub fn configure_printer_for_prefix(
    runtime: &WineRuntime,
    prefix: &Path,
    default_name: Option<&str>,
    choice: PrinterSetupChoice,
) -> Result<(), String> {
    match choice {
        PrinterSetupChoice::None | PrinterSetupChoice::ModuleDefault => {
            println!("    (printer disabled for this setup)");
            Ok(())
        }
        PrinterSetupChoice::Pdf { out_dir, open } => {
            let bin = env::current_exe()
                .map_err(|e| format!("Failed resolving portconduit binary: {e}"))?;
            let printer_name = default_name.unwrap_or(DEFAULT_PDF_PRINTER_NAME);
            let sink_cfg = PrintSinkConfig {
                mode: PrintSinkMode::Pdf,
                out_dir,
                tcp_target: None,
                cups_printer: None,
                open_after: open,
                keep_ps: false,
            };
            let port_cmd = build_pipe_port_command(&bin, &sink_cfg)?;
            install_wine_printer(runtime, prefix, printer_name, &port_cmd, true)
        }
        PrinterSetupChoice::Tcp { target } => {
            let bin = env::current_exe()
                .map_err(|e| format!("Failed resolving portconduit binary: {e}"))?;
            let sink_cfg = PrintSinkConfig {
                mode: PrintSinkMode::Tcp,
                out_dir: None,
                tcp_target: Some(target),
                cups_printer: None,
                open_after: false,
                keep_ps: false,
            };
            let port_cmd = build_pipe_port_command(&bin, &sink_cfg)?;
            install_wine_printer(runtime, prefix, DEFAULT_TCP_PRINTER_NAME, &port_cmd, true)
        }
        PrinterSetupChoice::Cups { printer } => {
            let bin = env::current_exe()
                .map_err(|e| format!("Failed resolving portconduit binary: {e}"))?;
            let sink_cfg = PrintSinkConfig {
                mode: PrintSinkMode::Cups,
                out_dir: None,
                tcp_target: None,
                cups_printer: Some(printer.clone()),
                open_after: false,
                keep_ps: false,
            };
            let port_cmd = build_pipe_port_command(&bin, &sink_cfg)?;
            install_wine_printer(runtime, prefix, &printer, &port_cmd, true)
        }
    }
}

/// Explicit setup rebuilds the selected prefix, including any existing contents.
pub fn setup_module(
    manifest: &ModuleManifest,
    runtime: &WineRuntime,
    prefix: &Path,
    explicit_installer: Option<&Path>,
    install_mode: InstallMode,
    printer_choice: PrinterSetupChoice,
) -> Result<(), String> {
    kill_wineserver(runtime, prefix);
    if prefix.exists() {
        fs::remove_dir_all(prefix)
            .map_err(|e| format!("Failed clearing old prefix {}: {e}", prefix.display()))?;
    }
    install_module(
        manifest,
        runtime,
        prefix,
        explicit_installer,
        install_mode,
        printer_choice,
    )
}

/// Install a module in a new prefix. A filename match must never erase an
/// existing container, even if a second installer races to create it.
pub fn install_module(
    manifest: &ModuleManifest,
    runtime: &WineRuntime,
    prefix: &Path,
    explicit_installer: Option<&Path>,
    install_mode: InstallMode,
    printer_choice: PrinterSetupChoice,
) -> Result<(), String> {
    let deps_dir = default_state_root().join("deps");

    println!("==> Module:     {} ({})", manifest.name, manifest.id);
    println!("==> Mode:       {:?}", install_mode);
    println!("==> WINE_BIN:   {}", runtime.wine_bin.display());
    println!("==> WINEPREFIX: {}", prefix.display());

    println!("[1/4] Initializing clean Wine prefix...");
    if let Some(parent) = prefix.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
    }
    fs::create_dir(prefix).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("Module `{}` needs a new prefix. {} already exists. Choose a fresh --prefix or use --no-module for a generic install.", manifest.id, prefix.display())
        } else {
            format!("Failed creating prefix {}: {e}", prefix.display())
        }
    })?;
    ensure_prefix(runtime, prefix)?;

    println!("[2/4] Running installer...");
    if let Some(inst) = &manifest.installer {
        run_installer(
            runtime,
            prefix,
            inst,
            manifest,
            explicit_installer,
            &deps_dir,
            install_mode,
        )?;
    } else {
        println!("    (no installer declared)");
    }

    println!(
        "[3/4] Applying module patches ({} steps)...",
        manifest.patches.len()
    );
    for patch in &manifest.patches {
        apply_patch(runtime, prefix, patch, &deps_dir)?;
    }

    if !manifest.is_installed(prefix) {
        return Err(format!(
            "Expected executable {} was not found after setup.",
            manifest.executable_path(prefix).display()
        ));
    }

    println!("[4/4] Configuring printer capability...");
    let effective_choice = match printer_choice {
        PrinterSetupChoice::ModuleDefault => {
            match manifest.printer.as_ref().map(|p| p.recommended.as_str()) {
                Some("pdf") => PrinterSetupChoice::Pdf {
                    out_dir: None,
                    open: true,
                },
                Some("tcp") => PrinterSetupChoice::Tcp {
                    target: "127.0.0.1:9100".to_string(),
                },
                _ => PrinterSetupChoice::None,
            }
        }
        other => other,
    };

    configure_printer_for_prefix(
        runtime,
        prefix,
        manifest
            .printer
            .as_ref()
            .and_then(|p| p.default_name.as_deref()),
        effective_choice,
    )?;

    println!();
    println!("Setup complete for `{}`!", manifest.id);
    Ok(())
}

/// Installs any arbitrary Windows installer `.exe` into a virtual Windows container (`prefix`),
/// either interactively (wizard GUI) or silently (`/VERYSILENT`), with optional printer attachment.
pub fn install_generic_exe(
    runtime: &WineRuntime,
    prefix: &Path,
    installer_exe: &Path,
    install_mode: InstallMode,
    printer_choice: PrinterSetupChoice,
) -> Result<(), String> {
    if !installer_exe.is_file() {
        return Err(format!("Installer not found: {}", installer_exe.display()));
    }
    println!("==> Installing: {}", installer_exe.display());
    println!("==> Mode:       {:?}", install_mode);
    println!("==> Container:  {}", prefix.display());

    ensure_prefix(runtime, prefix)?;

    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    cmd.arg(installer_exe);
    if install_mode == InstallMode::Silent {
        cmd.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("Failed launching installer: {e}"))?;
    wait_wineserver(runtime, prefix);
    if !status.success() {
        return Err(format!("Installer exited with {status}"));
    }

    configure_printer_for_prefix(runtime, prefix, None, printer_choice)?;
    println!(
        "Installation finished inside container: {}",
        prefix.display()
    );
    Ok(())
}
