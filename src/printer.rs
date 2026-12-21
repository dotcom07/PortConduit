use crate::{
    paths::{default_state_root, home_dir},
    prefix::{configure_wine_cmd, ensure_prefix, kill_wineserver},
    runtime::{OFFICIAL_MACOS_GS_PKG_PAGE, WineRuntime, detect_gs},
};
use serde::Serialize;
use std::{
    env, fs,
    io::{self, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const DEFAULT_PDF_PRINTER_NAME: &str = "HP Color LaserJet CP2025";
pub const DEFAULT_TCP_PRINTER_NAME: &str = "Samsung CLP-680 Series";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintSinkMode {
    Pdf,
    Tcp,
    Cups,
}

#[derive(Debug, Clone)]
pub struct PrintSinkConfig {
    pub mode: PrintSinkMode,
    pub out_dir: Option<PathBuf>,
    pub tcp_target: Option<String>,
    pub cups_printer: Option<String>,
    pub open_after: bool,
    pub keep_ps: bool,
}

fn timestamp_slug() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Use macOS `date` for human-readable local timestamp, fallback to epoch
    Command::new("/bin/date")
        .arg("+%Y%m%d_%H%M%S")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| secs.to_string())
}

fn convert_ps_to_pdf(ps_path: &Path, pdf_path: &Path) -> Result<(), String> {
    if let Some(gs) = detect_gs() {
        let status = Command::new(&gs)
            .args([
                "-q",
                "-dNOPAUSE",
                "-dBATCH",
                "-dSAFER",
                "-sDEVICE=pdfwrite",
                "-dPDFSETTINGS=/prepress",
                "-dAutoRotatePages=/None",
            ])
            .arg(format!("-sOutputFile={}", pdf_path.display()))
            .arg(ps_path)
            .status()
            .map_err(|e| format!("Failed launching Ghostscript ({}): {e}", gs.display()))?;
        if status.success() && pdf_path.is_file() {
            return Ok(());
        }
        return Err(format!("Ghostscript failed with status {status}"));
    }

    // Fallback to macOS cupsfilter if Ghostscript is not installed
    let out = Command::new("/usr/sbin/cupsfilter")
        .args(["-i", "application/postscript", "-m", "application/pdf"])
        .arg(ps_path)
        .output()
        .map_err(|e| format!("Ghostscript not found and cupsfilter failed: {e}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!(
            "Ghostscript (`gs`) is required to convert PostScript to PDF on macOS 14+ (cupsfilter stderr: {}). \
             Run `portconduit runtime install-pdf` or install the macOS Ghostscript .pkg from {OFFICIAL_MACOS_GS_PKG_PAGE}.",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    fs::write(pdf_path, &out.stdout)
        .map_err(|e| format!("Failed writing PDF {}: {e}", pdf_path.display()))?;
    Ok(())
}

/// Reads PostScript from stdin (piped by Wine's `localspl.so` `PORT_IS_PIPE`) and
/// handles PDF saving, TCP forwarding (e.g. to ebp374_x64.exe / Raw 9100), or CUPS printing.
pub fn run_print_sink(cfg: &PrintSinkConfig) -> Result<(), String> {
    let mut ps_bytes = Vec::new();
    io::stdin()
        .read_to_end(&mut ps_bytes)
        .map_err(|e| format!("Failed reading PostScript stream from stdin: {e}"))?;

    let log_dir = default_state_root().join("print_logs");
    let _ = fs::create_dir_all(&log_dir);
    let slug = timestamp_slug();

    if ps_bytes.is_empty() {
        let _ = fs::write(
            log_dir.join(format!("sink_{slug}.log")),
            "Received empty print stream (0 bytes)\n",
        );
        return Ok(());
    }

    let tmp_ps = log_dir.join(format!("job_{slug}.ps"));
    fs::write(&tmp_ps, &ps_bytes)
        .map_err(|e| format!("Failed writing spool PostScript {}: {e}", tmp_ps.display()))?;

    let result = match cfg.mode {
        PrintSinkMode::Pdf => {
            let out_dir = cfg.out_dir.clone().unwrap_or_else(|| {
                home_dir()
                    .map(|h| h.join("Desktop"))
                    .unwrap_or_else(|| default_state_root().join("pdfs"))
            });
            fs::create_dir_all(&out_dir)
                .map_err(|e| format!("Failed creating output dir {}: {e}", out_dir.display()))?;
            let pdf_path = out_dir.join(format!("PortConduit_{slug}.pdf"));
            convert_ps_to_pdf(&tmp_ps, &pdf_path)?;
            let _ = fs::write(
                log_dir.join(format!("sink_{slug}.log")),
                format!(
                    "mode=pdf ps_bytes={} pdf={}\n",
                    ps_bytes.len(),
                    pdf_path.display()
                ),
            );
            if cfg.open_after {
                let _ = Command::new("/usr/bin/open").arg(&pdf_path).spawn();
            }
            Ok(())
        }
        PrintSinkMode::Tcp => {
            let target = cfg.tcp_target.as_deref().unwrap_or("127.0.0.1:9100");
            let mut stream = TcpStream::connect(target)
                .map_err(|e| format!("Failed connecting to TCP print target {target}: {e}"))?;
            let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
            stream
                .write_all(&ps_bytes)
                .map_err(|e| format!("Failed streaming PostScript to {target}: {e}"))?;
            stream
                .flush()
                .map_err(|e| format!("Failed flushing TCP stream to {target}: {e}"))?;
            let _ = fs::write(
                log_dir.join(format!("sink_{slug}.log")),
                format!("mode=tcp ps_bytes={} target={target}\n", ps_bytes.len()),
            );
            Ok(())
        }
        PrintSinkMode::Cups => {
            let printer = cfg
                .cups_printer
                .as_deref()
                .ok_or_else(|| "Missing --printer for cups mode".to_string())?;
            let tmp_pdf = log_dir.join(format!("job_{slug}.pdf"));
            convert_ps_to_pdf(&tmp_ps, &tmp_pdf)?;
            let status = Command::new("/usr/bin/lpr")
                .args(["-P", printer])
                .arg(&tmp_pdf)
                .status()
                .map_err(|e| format!("Failed launching lpr: {e}"))?;
            let _ = fs::remove_file(&tmp_pdf);
            if !status.success() {
                return Err(format!("lpr -P {printer} failed ({status})"));
            }
            let _ = fs::write(
                log_dir.join(format!("sink_{slug}.log")),
                format!("mode=cups ps_bytes={} printer={printer}\n", ps_bytes.len()),
            );
            Ok(())
        }
    };

    if !cfg.keep_ps && result.is_ok() {
        let _ = fs::remove_file(&tmp_ps);
    } else if let Err(ref e) = result {
        let _ = fs::write(
            log_dir.join(format!("sink_{slug}_err.log")),
            format!("error: {e}\nps_file: {}\n", tmp_ps.display()),
        );
    }

    result
}

fn reg_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Builds the Wine `PORT_IS_PIPE` port command string (guaranteed to contain no commas `,`
/// so printer-pooling checks in apps such as `REPORTX.exe` pass).
pub fn build_pipe_port_command(
    portconduit_bin: &Path,
    cfg: &PrintSinkConfig,
) -> Result<String, String> {
    let bin = fs::canonicalize(portconduit_bin).unwrap_or_else(|_| portconduit_bin.to_path_buf());
    let bin_str = bin.to_string_lossy();
    if bin_str.contains(',') {
        return Err(format!(
            "PortConduit binary path cannot contain commas (printer pooling check): {bin_str}"
        ));
    }

    let mut cmd = format!("|'{}' print-sink", bin_str.replace('\'', "'\\''"));
    match cfg.mode {
        PrintSinkMode::Pdf => {
            cmd.push_str(" --mode pdf");
            if let Some(dir) = &cfg.out_dir {
                let d = dir.to_string_lossy();
                if d.contains(',') {
                    return Err(format!("Output directory cannot contain commas: {d}"));
                }
                cmd.push_str(&format!(" --out-dir '{}'", d.replace('\'', "'\\''")));
            }
            if cfg.open_after {
                cmd.push_str(" --open");
            }
        }
        PrintSinkMode::Tcp => {
            let target = cfg.tcp_target.as_deref().unwrap_or("127.0.0.1:9100");
            if target.contains(',') {
                return Err(format!("TCP target cannot contain commas: {target}"));
            }
            cmd.push_str(&format!(
                " --mode tcp --target '{}'",
                target.replace('\'', "'\\''")
            ));
        }
        PrintSinkMode::Cups => {
            let printer = cfg
                .cups_printer
                .as_deref()
                .ok_or_else(|| "Missing --cups-printer for cups mode".to_string())?;
            if printer.contains(',') {
                return Err(format!(
                    "CUPS printer name cannot contain commas: {printer}"
                ));
            }
            cmd.push_str(&format!(
                " --mode cups --printer '{}'",
                printer.replace('\'', "'\\''")
            ));
        }
    }
    if cfg.keep_ps {
        cmd.push_str(" --keep-ps");
    }
    Ok(cmd)
}

/// Registers a `wineps.drv` PostScript printer (A4, hardware model name, `PORT_IS_PIPE`)
/// inside a Wine prefix so Windows apps can enumerate, configure, and print to macOS
/// PDF / TCP (e.g. ebp374_x64.exe) / CUPS without needing CUPS linked into Wine.
pub fn install_wine_printer(
    runtime: &WineRuntime,
    prefix: &Path,
    printer_name: &str,
    port_cmd: &str,
    set_default: bool,
) -> Result<(), String> {
    if printer_name.contains(',') || port_cmd.contains(',') {
        return Err("Printer name and port command must not contain commas.".into());
    }
    ensure_prefix(runtime, prefix)?;

    let name_esc = reg_escape(printer_name);
    let port_esc = reg_escape(port_cmd);

    let mut reg = format!(
        "Windows Registry Editor Version 5.00\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\Print\\Printers\\{name_esc}]\r\n\
         \"Attributes\"=dword:00000000\r\n\
         \"Datatype\"=\"RAW\"\r\n\
         \"Default Priority\"=dword:00000000\r\n\
         \"Description\"=\"PortConduit Printer\"\r\n\
         \"Location\"=\"macOS\"\r\n\
         \"Name\"=\"{name_esc}\"\r\n\
         \"Parameters\"=\"\"\r\n\
         \"Port\"=\"{port_esc}\"\r\n\
         \"Print Processor\"=\"wineps\"\r\n\
         \"Printer Driver\"=\"{name_esc}\"\r\n\
         \"Priority\"=dword:00000001\r\n\
         \"Separator File\"=\"\"\r\n\
         \"Share Name\"=\"\"\r\n\
         \"StartTime\"=dword:00000000\r\n\
         \"Status\"=dword:04000000\r\n\
         \"UntilTime\"=dword:00000000\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\Print\\Printers\\{name_esc}\\PPD Overrides]\r\n\
         \"DefaultPageSize\"=\"A4\"\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Ports]\r\n\
         \"{port_esc}\"=\"\"\r\n\r\n\
         [HKEY_CURRENT_USER\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Devices]\r\n\
         \"{name_esc}\"=\"wineps.drv,{port_esc}\"\r\n\r\n\
         [HKEY_CURRENT_USER\\Software\\Microsoft\\Windows NT\\CurrentVersion\\PrinterPorts]\r\n\
         \"{name_esc}\"=\"wineps.drv,{port_esc},15,45\"\r\n"
    );

    if set_default {
        reg.push_str(&format!(
            "\r\n[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Windows]\r\n\
             \"Device\"=\"{name_esc},wineps.drv,{port_esc}\"\r\n"
        ));
    }

    let tmp_reg = env::temp_dir().join(format!("portconduit-printer-{}.reg", std::process::id()));
    fs::write(&tmp_reg, reg).map_err(|e| format!("Failed writing temp .reg file: {e}"))?;

    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    let status = cmd
        .arg("regedit")
        .arg(&tmp_reg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Failed invoking wine regedit: {e}"))?;
    let _ = fs::remove_file(&tmp_reg);
    if !status.success() {
        return Err(format!("wine regedit failed ({status})"));
    }

    kill_wineserver(runtime, prefix);
    println!("Installed Wine printer `{printer_name}` -> {port_cmd}");
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CupsPrinterInfo {
    pub name: String,
    pub display_name: String,
}

/// Parses `lpstat -l -p` output into queue IDs paired with human-readable descriptions.
pub fn parse_lpstat_long_printers(output: &str) -> Vec<CupsPrinterInfo> {
    let mut printers: Vec<CupsPrinterInfo> = Vec::new();
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("printer ")
            && let Some(name) = rest.split_whitespace().next()
        {
            printers.push(CupsPrinterInfo {
                name: name.to_string(),
                display_name: name.to_string(),
            });
        } else if let Some(desc) = line.trim_start().strip_prefix("Description:")
            && let Some(last) = printers.last_mut()
        {
            let trimmed = desc.trim();
            if !trimmed.is_empty() {
                last.display_name = trimmed.to_string();
            }
        }
    }
    printers
}

/// Returns macOS CUPS printers with queue IDs and human-readable display names.
pub fn list_cups_printers() -> Vec<CupsPrinterInfo> {
    let Ok(out) = Command::new("/usr/bin/lpstat").args(["-l", "-p"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_lpstat_long_printers(&String::from_utf8_lossy(&out.stdout))
}

/// Returns macOS CUPS printer queue IDs reported by `lpstat -p`.
pub fn list_cups_printer_names() -> Vec<String> {
    list_cups_printers().into_iter().map(|p| p.name).collect()
}

/// Returns registered Wine printer names from `<prefix>/system.reg`.
pub fn list_wine_printer_names(prefix: &Path) -> Vec<String> {
    let sys_reg = prefix.join("system.reg");
    let Ok(txt) = fs::read_to_string(&sys_reg) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let marker = "[System\\\\ControlSet001\\\\Control\\\\Print\\\\Printers\\\\";
    for line in txt.lines() {
        if let Some(rest) = line.strip_prefix(marker)
            && let Some(end) = rest.find(']')
        {
            let key = &rest[..end];
            if !key.contains("\\\\") {
                names.push(key.to_string());
            }
        }
    }
    names
}

/// Lists macOS CUPS printers and Wine registry printers for a prefix.
pub fn list_printers(prefix: &Path) {
    println!("=== macOS CUPS printers (lpstat -l -p) ===");
    let cups = list_cups_printers();
    if cups.is_empty() {
        println!("  (none)");
    } else {
        for p in cups {
            if p.display_name == p.name {
                println!("  {}", p.name);
            } else {
                println!("  {} ({})", p.display_name, p.name);
            }
        }
    }

    println!("\n=== Wine printers in {} ===", prefix.display());
    let wine = list_wine_printer_names(prefix);
    if wine.is_empty() {
        println!("  (none registered — run `portconduit printer install`)");
    } else {
        for name in wine {
            println!("  {name}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_comma_free_pipe_commands() {
        let bin = PathBuf::from("/usr/local/bin/portconduit");
        let pdf_cmd = build_pipe_port_command(
            &bin,
            &PrintSinkConfig {
                mode: PrintSinkMode::Pdf,
                out_dir: None,
                tcp_target: None,
                cups_printer: None,
                open_after: true,
                keep_ps: false,
            },
        )
        .unwrap();
        assert!(pdf_cmd.starts_with("|'"));
        assert!(!pdf_cmd.contains(','));
        assert!(pdf_cmd.contains("--mode pdf"));
        assert!(pdf_cmd.contains("--open"));

        let tcp_cmd = build_pipe_port_command(
            &bin,
            &PrintSinkConfig {
                mode: PrintSinkMode::Tcp,
                out_dir: None,
                tcp_target: Some("127.0.0.1:9100".into()),
                cups_printer: None,
                open_after: false,
                keep_ps: false,
            },
        )
        .unwrap();
        assert!(!tcp_cmd.contains(','));
        assert!(tcp_cmd.contains("--mode tcp --target '127.0.0.1:9100'"));
    }

    #[test]
    fn parses_lpstat_long_descriptions_with_unicode() {
        let sample = "\
printer Canon_MF645C__home_ is idle.  enabled since Mon Jan  1 00:00:00 2026
\tForm mounted:
\tDescription: Canon MF645C (거실)
printer Plain_Queue is idle.
";
        let list = parse_lpstat_long_printers(sample);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Canon_MF645C__home_");
        assert_eq!(list[0].display_name, "Canon MF645C (거실)");
        assert_eq!(list[1].name, "Plain_Queue");
        assert_eq!(list[1].display_name, "Plain_Queue");
    }
}
