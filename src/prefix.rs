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

/// Returns `true` if `drive_c/windows/system32` exists but is completely empty,
/// which happens when a real `wineboot --init` run aborted before `wine.inf` ran.
pub fn is_partial_wine_prefix(prefix: &Path) -> bool {
    let sys32 = prefix.join("drive_c/windows/system32");
    if !sys32.is_dir() {
        return false;
    }
    match fs::read_dir(&sys32) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => false,
    }
}

/// Initializes a Wine prefix if `drive_c` does not yet exist, and recovers if
/// an earlier `wineboot --init` failed (e.g. exit 53 `c0000135` during first-run
/// macOS Gatekeeper/AMFI dylib scanning) or left `drive_c/windows/system32` empty.
pub fn ensure_prefix(runtime: &WineRuntime, prefix: &Path) -> Result<(), String> {
    let drive_c_exists = prefix.join("drive_c").is_dir();
    if drive_c_exists && !is_partial_wine_prefix(prefix) {
        return Ok(());
    }
    fs::create_dir_all(prefix)
        .map_err(|e| format!("Failed to create Wine prefix {}: {e}", prefix.display()))?;

    let mut cmd = Command::new(&runtime.wine_bin);
    configure_wine_cmd(&mut cmd, prefix);
    if drive_c_exists && is_partial_wine_prefix(prefix) {
        let _ = fs::remove_file(prefix.join(".update-timestamp"));
        cmd.args(["wineboot", "--update"]);
    } else {
        cmd.args(["wineboot", "--init"]);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("Failed to run wineboot: {e}"))?;
    wait_wineserver(runtime, prefix);

    // On first-ever launch of a freshly downloaded Wine runtime, macOS Gatekeeper/AMFI
    // scanning can delay or interrupt Wine startup (producing exit 53 `could not load
    // kernel32.dll, status c0000135` or an empty `drive_c/windows/system32` while
    // `.update-timestamp` is already written). Once macOS caches the scan, a single
    // clean retry succeeds immediately.
    if !status.success() || is_partial_wine_prefix(prefix) {
        eprintln!(
            "    First wineboot attempt did not complete ({status}); retrying prefix initialization..."
        );
        kill_wineserver(runtime, prefix);
        let _ = fs::remove_file(prefix.join(".update-timestamp"));

        let mut retry = Command::new(&runtime.wine_bin);
        configure_wine_cmd(&mut retry, prefix);
        if prefix.join("drive_c").is_dir() && is_partial_wine_prefix(prefix) {
            retry.args(["wineboot", "--update"]);
        } else {
            retry.args(["wineboot", "--init"]);
        }
        let retry_status = retry
            .status()
            .map_err(|e| format!("Failed to run wineboot retry: {e}"))?;
        wait_wineserver(runtime, prefix);

        if !retry_status.success() {
            return Err(format!("wineboot failed after retry ({retry_status})"));
        }
        if is_partial_wine_prefix(prefix) {
            return Err(format!(
                "Wine prefix initialization was incomplete (drive_c/windows/system32 is empty in {}). Please retry.",
                prefix.display()
            ));
        }
    }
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
    // Always detach stdin/stdout/stderr from parent pipes (critical when invoked from
    // Chrome Native Messaging stdio host so Wine/wineserver cannot hold Chrome's pipe open).
    cmd.stdin(Stdio::null());
    let mut redirected = false;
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
            redirected = true;
        }
    }
    if !redirected {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_empty_system32_as_partial_prefix() {
        let base =
            std::env::temp_dir().join(format!("portconduit-prefix-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        // Fresh directory without system32 (e.g. minimal test stub) is not flagged partial.
        fs::create_dir_all(base.join("drive_c")).unwrap();
        assert!(!is_partial_wine_prefix(&base));

        // Real wineboot partial failure leaves an empty drive_c/windows/system32.
        fs::create_dir_all(base.join("drive_c/windows/system32")).unwrap();
        assert!(is_partial_wine_prefix(&base));

        // Once wine.inf populates system32, it is no longer partial.
        fs::write(base.join("drive_c/windows/system32/kernel32.dll"), b"mz").unwrap();
        assert!(!is_partial_wine_prefix(&base));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ensure_prefix_retries_after_first_run_exit_53() {
        use std::os::unix::fs::PermissionsExt;

        let base =
            std::env::temp_dir().join(format!("portconduit-retry53-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let marker = base.join("attempted");
        let fake_wine = base.join("wine");
        let fake_wineserver = base.join("wineserver");
        fs::write(
            &fake_wine,
            format!(
                r#"#!/bin/sh
if [ ! -f "{marker}" ]; then
  touch "{marker}"
  mkdir -p "$WINEPREFIX/drive_c/windows/system32"
  echo "12345" > "$WINEPREFIX/.update-timestamp"
  exit 53
fi
mkdir -p "$WINEPREFIX/drive_c/windows/system32"
printf "mz" > "$WINEPREFIX/drive_c/windows/system32/kernel32.dll"
exit 0
"#,
                marker = marker.display()
            ),
        )
        .unwrap();
        fs::write(&fake_wineserver, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&fake_wine, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&fake_wineserver, fs::Permissions::from_mode(0o700)).unwrap();

        let runtime = WineRuntime::from_wine_bin(fake_wine);
        let prefix = base.join("pfx");
        ensure_prefix(&runtime, &prefix).expect("retry should recover from exit 53");
        assert!(
            prefix
                .join("drive_c/windows/system32/kernel32.dll")
                .is_file()
        );

        let _ = fs::remove_dir_all(&base);
    }
}
