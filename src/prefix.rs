use crate::{printer::list_wine_printer_names, runtime::WineRuntime};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[derive(Debug, Clone, Serialize)]
pub struct ContainerInfo {
    pub name: String,
    pub path: String,
    pub drive_c: String,
    pub initialized: bool,
    pub printers: Vec<String>,
}

/// Lists all managed virtual Windows containers under `<state_root>/prefixes/`.
pub fn list_containers(state_root: &Path) -> Vec<ContainerInfo> {
    let prefixes_dir = state_root.join("prefixes");
    let Ok(entries) = fs::read_dir(&prefixes_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let drive_c = path.join("drive_c");
        out.push(ContainerInfo {
            name,
            path: path.to_string_lossy().into_owned(),
            drive_c: drive_c.to_string_lossy().into_owned(),
            initialized: drive_c.is_dir(),
            printers: list_wine_printer_names(&path),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Opens the container's virtual Windows `drive_c` folder in macOS Finder.
pub fn open_container_in_finder(prefix: &Path) -> Result<(), String> {
    let drive_c = prefix.join("drive_c");
    let target = if drive_c.is_dir() {
        drive_c
    } else if prefix.is_dir() {
        prefix.to_path_buf()
    } else {
        return Err(format!("Container does not exist: {}", prefix.display()));
    };
    let status = Command::new("/usr/bin/open")
        .arg(&target)
        .status()
        .map_err(|e| format!("Failed launching Finder: {e}"))?;
    if !status.success() {
        return Err(format!("open {} failed ({status})", target.display()));
    }
    Ok(())
}

/// Deletes a managed container directory safely.
pub fn delete_container(prefix: &Path) -> Result<(), String> {
    if !prefix.exists() {
        return Err(format!("Container does not exist: {}", prefix.display()));
    }
    fs::remove_dir_all(prefix)
        .map_err(|e| format!("Failed removing container {}: {e}", prefix.display()))
}

/// Applies consistent environment variables for running Wine processes under a prefix.
pub fn configure_wine_cmd(cmd: &mut Command, prefix: &Path) {
    cmd.env("WINEPREFIX", prefix)
        .env("MVK_CONFIG_LOG_LEVEL", "0");
    if std::env::var_os("WINEDEBUG").is_none() {
        cmd.env("WINEDEBUG", "-all");
    }
    if std::env::var_os("LANG").is_none() {
        cmd.env("LANG", "ko_KR.UTF-8");
    }
}

/// Terminates any lingering wineserver processes for `prefix`.
pub fn kill_wineserver(runtime: &WineRuntime, prefix: &Path) {
    let mut cmd = Command::new(&runtime.wineserver_bin);
    configure_wine_cmd(&mut cmd, prefix);
    let _ = cmd
        .arg("-k")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Waits for wineserver to flush registry and shut down cleanly.
pub fn wait_wineserver(runtime: &WineRuntime, prefix: &Path) {
    let mut cmd = Command::new(&runtime.wineserver_bin);
    configure_wine_cmd(&mut cmd, prefix);
    let _ = cmd
        .arg("-w")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Initializes a Wine prefix if `drive_c` does not yet exist.
pub fn ensure_prefix(runtime: &WineRuntime, prefix: &Path) -> Result<(), String> {
    if prefix.join("drive_c").is_dir() {
        return Ok(());
    }
    fs::create_dir_all(prefix)
        .map_err(|e| format!("Failed to create Wine prefix {}: {e}", prefix.display()))?;
    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    let status = cmd
        .args(["wineboot", "--init"])
        .status()
        .map_err(|e| format!("Failed to run wineboot --init: {e}"))?;
    if !status.success() {
        return Err(format!("wineboot --init failed ({status})"));
    }
    wait_wineserver(runtime, prefix);
    Ok(())
}

/// Returns the 32-bit Windows system directory inside a Wine prefix (`syswow64` on WoW64, else `system32`).
pub fn sys32_dir(prefix: &Path) -> PathBuf {
    let wow64 = prefix.join("drive_c/windows/syswow64");
    if wow64.is_dir() {
        wow64
    } else {
        prefix.join("drive_c/windows/system32")
    }
}

/// Spawns a Windows executable detached in the given Wine prefix.
pub fn spawn_exe(
    runtime: &WineRuntime,
    prefix: &Path,
    exe: &Path,
    args: &[String],
    cwd: Option<&Path>,
    dll_overrides: Option<&str>,
    log_file: Option<&Path>,
) -> Result<Child, String> {
    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    if let Some(overrides) = dll_overrides {
        cmd.env("WINEDLLOVERRIDES", overrides);
    }
    cmd.arg(exe).args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    if let Some(log_path) = log_file {
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(out) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            && let Ok(err) = out.try_clone()
        {
            cmd.stdout(Stdio::from(out)).stderr(Stdio::from(err));
        }
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))
}

/// Runs a Windows executable in the foreground (for `portconduit run <exe>`).
pub fn run_exe_foreground(
    runtime: &WineRuntime,
    prefix: &Path,
    exe: &Path,
    args: &[String],
    dll_overrides: Option<&str>,
) -> Result<i32, String> {
    ensure_prefix(runtime, prefix)?;
    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    if let Some(overrides) = dll_overrides {
        cmd.env("WINEDLLOVERRIDES", overrides);
    }
    if let Some(parent) = exe.parent()
        && parent.is_dir()
    {
        cmd.current_dir(parent);
    }
    let status = cmd
        .arg(exe)
        .args(args)
        .status()
        .map_err(|e| format!("Failed to run {}: {e}", exe.display()))?;
    Ok(status.code().unwrap_or(1))
}
