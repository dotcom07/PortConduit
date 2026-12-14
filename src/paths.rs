use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Returns the user's home directory, if available.
pub fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn is_portconduit_repo_root(dir: &Path) -> bool {
    let cargo_toml = dir.join("Cargo.toml");
    if !cargo_toml.is_file() || !dir.join("modules").is_dir() {
        return false;
    }
    fs::read_to_string(&cargo_toml)
        .map(|s| s.contains("name = \"portconduit\""))
        .unwrap_or(false)
}

/// Detects the PortConduit repository root when invoked from inside a checkout
/// (looks for `Cargo.toml` declaring `name = "portconduit"` alongside `modules/`).
pub fn find_repo_root() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.to_path_buf());
    }
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }

    for start in candidates {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cur {
            if is_portconduit_repo_root(dir) {
                return Some(dir.to_path_buf());
            }
            cur = dir.parent();
        }
    }
    None
}

/// Default root directory for PortConduit local state (runtimes, prefixes, logs).
///
/// Priority:
/// 1. `PORTCONDUIT_STATE_DIR`
/// 2. `<repo>/local` when running inside a repository checkout
/// 3. `~/Library/Application Support/PortConduit`
pub fn default_state_root() -> PathBuf {
    if let Some(dir) = env::var_os("PORTCONDUIT_STATE_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(repo) = find_repo_root() {
        return repo.join("local");
    }
    if let Some(home) = home_dir() {
        return home.join("Library/Application Support/PortConduit");
    }
    PathBuf::from(".portconduit")
}

/// Default directory where downloaded Wine runtimes are unpacked.
pub fn default_runtime_root() -> PathBuf {
    if let Some(dir) = env::var_os("PORTCONDUIT_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    default_state_root().join("runtime")
}

/// Default Wine prefix path for a named module or app (e.g. `digitalzone-reportx` or `default`).
pub fn default_prefix_for(name: &str) -> PathBuf {
    if name == "digitalzone-reportx"
        && let Some(explicit) = env::var_os("REPORTX_WINEPREFIX")
    {
        return PathBuf::from(explicit);
    }
    default_state_root().join("prefixes").join(name)
}
