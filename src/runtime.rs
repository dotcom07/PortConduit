use crate::paths::{default_runtime_root, find_repo_root, home_dir};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub const DEFAULT_RUNTIME_REPO: &str = "dotcom07/PortCellar";
pub const DEFAULT_RUNTIME_VERSION: &str = "v0.1.0-alpha.4";
pub const DEFAULT_RUNTIME_NAME: &str = "cellar-wine-11.0-cx26";
pub const DEFAULT_RUNTIME_ASSET: &str = "cellar-wine-11.0-cx26.tar.xz";
pub const OFFICIAL_MACOS_GS_PKG_PAGE: &str = "https://pages.uoregon.edu/koch/";
pub const DEFAULT_GS_ARCHIVE_URL: &str = "https://github.com/dotcom07/PortConduit/releases/download/gs-10.05.0/portconduit-gs-10.05.0-macos-arm64.tar.gz";
pub const DEFAULT_GS_ARCHIVE_SHA256: &str =
    "9769f14e3d765a8d144cf9404eca132a8d704481b2d540971c44533d67b14679";

#[derive(Debug, Clone)]
pub struct WineRuntime {
    pub wine_bin: PathBuf,
    pub wineserver_bin: PathBuf,
}

impl WineRuntime {
    pub fn from_wine_bin(wine_bin: PathBuf) -> Self {
        let wineserver_bin = wine_bin
            .parent()
            .map(|p| p.join("wineserver"))
            .unwrap_or_else(|| PathBuf::from("wineserver"));
        Self {
            wine_bin,
            wineserver_bin,
        }
    }
}

fn is_executable_file(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(meta) => meta.is_file() && (meta.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

fn scan_runtime_parent(parent: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.reverse();
    for dir in dirs {
        let candidate = dir.join("bin/wine");
        if is_executable_file(&candidate) {
            out.push(candidate);
        }
    }
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn isolated_runtime_mode() -> bool {
    env::var("PORTCONDUIT_ISOLATED_RUNTIME")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Discovers a usable Wine binary in deterministic priority order:
/// 1. Explicit `--wine` argument
/// 2. `PORTCONDUIT_WINE_BIN` or `REPORTX_WINE_BIN`
/// 3. PortConduit local runtime directory (`local/runtime/*/bin/wine` or `PORTCONDUIT_RUNTIME_DIR`)
/// 4. User-level PortConduit / PortCellar runtime directories
/// 5. Installed `PortCellar.app` bundled runtime
/// 6. `wine` on `PATH`
pub fn detect_wine(explicit: Option<&Path>) -> Result<WineRuntime, String> {
    let mut candidates = Vec::new();

    if let Some(p) = explicit {
        if is_executable_file(p) {
            return Ok(WineRuntime::from_wine_bin(p.to_path_buf()));
        }
        return Err(format!(
            "Specified Wine binary is not executable: {}",
            p.display()
        ));
    }

    for var in ["PORTCONDUIT_WINE_BIN", "REPORTX_WINE_BIN"] {
        if let Some(val) = env::var_os(var) {
            let p = PathBuf::from(val);
            if is_executable_file(&p) {
                return Ok(WineRuntime::from_wine_bin(p));
            }
        }
    }

    scan_runtime_parent(&default_runtime_root(), &mut candidates);

    if let Some(repo) = find_repo_root() {
        scan_runtime_parent(&repo.join("local/runtime"), &mut candidates);
        scan_runtime_parent(&repo.join(".portconduit/runtimes"), &mut candidates);
    }

    if !isolated_runtime_mode() {
        if let Some(home) = home_dir() {
            scan_runtime_parent(
                &home.join("Applications/PortCellar.app/Contents/SharedSupport/Runtime"),
                &mut candidates,
            );
            scan_runtime_parent(
                &home.join("Library/Application Support/PortCellar/runtimes"),
                &mut candidates,
            );
        }

        scan_runtime_parent(
            Path::new("/Applications/PortCellar.app/Contents/SharedSupport/Runtime"),
            &mut candidates,
        );

        if let Some(in_path) = find_in_path("wine") {
            candidates.push(in_path);
        }
    }

    for c in candidates {
        if is_executable_file(&c) {
            return Ok(WineRuntime::from_wine_bin(c));
        }
    }

    Err(
        "No Wine binary found. Run `portconduit runtime install` or set PORTCONDUIT_WINE_BIN."
            .to_string(),
    )
}

/// Computes lowercase hex SHA-256 digest of a file.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

/// Parses a standard `SHA256SUMS.txt` file and returns the expected digest for `asset_name`.
pub fn parse_sha256sums(contents: &str, asset_name: &str) -> Option<String> {
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        let normalized = name.strip_prefix('*').unwrap_or(name);
        if normalized == asset_name
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn curl_download(url: &str, dest: &Path) -> Result<(), String> {
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--retry",
            "2",
            "--progress-bar",
            "--output",
        ])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("Failed to invoke curl: {e}"))?;

    if !status.success() {
        return Err(format!("curl failed ({status}) downloading {url}"));
    }
    Ok(())
}

/// Downloads and SHA-256 verifies the open-source WineCX 26.3.0 runtime into
/// `dest_root/cellar-wine-11.0-cx26/`.
pub fn install_runtime(
    version: Option<&str>,
    dest_root: Option<&Path>,
) -> Result<WineRuntime, String> {
    let ver = version.unwrap_or(DEFAULT_RUNTIME_VERSION);
    let root = dest_root
        .map(PathBuf::from)
        .unwrap_or_else(default_runtime_root);
    let target = root.join(DEFAULT_RUNTIME_NAME);
    let wine_bin = target.join("bin/wine");

    if is_executable_file(&wine_bin) {
        println!("Runtime already installed: {}", wine_bin.display());
        return Ok(WineRuntime::from_wine_bin(wine_bin));
    }

    let base = format!("https://github.com/{DEFAULT_RUNTIME_REPO}/releases/download/{ver}");
    let work = env::temp_dir().join(format!("portconduit-rt-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("Failed to create temp dir: {e}"))?;

    let result = (|| -> Result<WineRuntime, String> {
        let sums_path = work.join("SHA256SUMS.txt");
        let archive_path = work.join(DEFAULT_RUNTIME_ASSET);

        println!("Downloading SHA256SUMS.txt ({DEFAULT_RUNTIME_REPO} {ver})...");
        curl_download(&format!("{base}/SHA256SUMS.txt"), &sums_path)?;
        let sums_txt = fs::read_to_string(&sums_path)
            .map_err(|e| format!("Failed to read SHA256SUMS.txt: {e}"))?;
        let expected = parse_sha256sums(&sums_txt, DEFAULT_RUNTIME_ASSET)
            .ok_or_else(|| format!("{DEFAULT_RUNTIME_ASSET} not listed in SHA256SUMS.txt"))?;

        println!("Downloading {DEFAULT_RUNTIME_ASSET}...");
        curl_download(&format!("{base}/{DEFAULT_RUNTIME_ASSET}"), &archive_path)?;

        let actual = sha256_file(&archive_path)
            .map_err(|e| format!("Failed to hash {}: {e}", archive_path.display()))?;
        if actual != expected {
            return Err(format!(
                "SHA-256 mismatch for {DEFAULT_RUNTIME_ASSET}: expected {expected}, got {actual}"
            ));
        }
        println!("Checksum verified ({actual})");

        let extract_dir = work.join("extract");
        fs::create_dir_all(&extract_dir).map_err(|e| format!("mkdir extract failed: {e}"))?;
        let status = Command::new("tar")
            .arg("-xJf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&extract_dir)
            .status()
            .map_err(|e| format!("Failed to run tar: {e}"))?;
        if !status.success() {
            return Err(format!("tar extraction failed ({status})"));
        }

        let src_dir =
            if is_executable_file(&extract_dir.join(DEFAULT_RUNTIME_NAME).join("bin/wine")) {
                extract_dir.join(DEFAULT_RUNTIME_NAME)
            } else if is_executable_file(&extract_dir.join("bin/wine")) {
                extract_dir.clone()
            } else {
                return Err(format!("bin/wine not found inside {DEFAULT_RUNTIME_ASSET}"));
            };

        fs::create_dir_all(&root).map_err(|e| format!("Failed to create runtime root: {e}"))?;
        if target.exists() {
            fs::remove_dir_all(&target)
                .map_err(|e| format!("Failed to replace old runtime: {e}"))?;
        }
        fs::rename(&src_dir, &target).or_else(|_| {
            // Fallback across filesystems (e.g. /tmp -> external volume)
            let cp = Command::new("ditto")
                .arg(&src_dir)
                .arg(&target)
                .status()
                .map_err(|e| format!("Failed to run ditto: {e}"))?;
            if cp.success() {
                Ok(())
            } else {
                Err(format!("ditto copy failed ({cp})"))
            }
        })?;

        let final_bin = target.join("bin/wine");
        println!("Installed runtime: {}", final_bin.display());
        Ok(WineRuntime::from_wine_bin(final_bin))
    })();

    let _ = fs::remove_dir_all(&work);
    result
}

/// Returns a Homebrew binary path if Homebrew is installed on this Mac.
pub fn detect_brew() -> Option<PathBuf> {
    for candidate in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
        let p = PathBuf::from(candidate);
        if is_executable_file(&p) {
            return Some(p);
        }
    }
    find_in_path("brew")
}

/// Discovers Ghostscript (`gs`, used to convert Wine PostScript streams to PDF)
/// in deterministic priority order:
/// 1. `PORTCONDUIT_GS_BIN`
/// 2. PortConduit managed runtime (`<runtime_root>/ghostscript/bin/gs` or `gs/bin/gs`)
/// 3. Bundled helper next to `portconduit` (e.g. `PortConduit.app/Contents/Helpers/gs`)
/// 4. Standard macOS locations (`/opt/homebrew/bin/gs`, `/usr/local/bin/gs`, `/usr/bin/gs`)
/// 5. `gs` on `PATH`
pub fn detect_gs() -> Option<PathBuf> {
    if let Some(val) = env::var_os("PORTCONDUIT_GS_BIN") {
        let p = PathBuf::from(val);
        if is_executable_file(&p) {
            return Some(p);
        }
    }

    let mut roots = vec![default_runtime_root()];
    if let Some(repo) = find_repo_root() {
        roots.push(repo.join("local/runtime"));
    }
    if let Some(home) = home_dir() {
        roots.push(home.join("Library/Application Support/PortConduit/runtime"));
    }
    for root in roots {
        for sub in ["ghostscript/bin/gs", "gs/bin/gs"] {
            let candidate = root.join(sub);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("gs");
        if is_executable_file(&sibling) {
            return Some(sibling);
        }
    }

    if isolated_runtime_mode() {
        return None;
    }

    for candidate in ["/opt/homebrew/bin/gs", "/usr/local/bin/gs", "/usr/bin/gs"] {
        let p = PathBuf::from(candidate);
        if is_executable_file(&p) {
            return Some(p);
        }
    }

    find_in_path("gs")
}

fn find_gs_inside_dir(dir: &Path) -> Option<PathBuf> {
    let direct = [
        dir.join("bin/gs"),
        dir.join("ghostscript/bin/gs"),
        dir.join("gs"),
    ];
    for c in direct {
        if is_executable_file(&c) {
            return Some(c);
        }
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let nested = p.join("bin/gs");
            if is_executable_file(&nested) {
                return Some(nested);
            }
        }
    }
    None
}

/// Installs Ghostscript (`gs`) for PDF conversion and macOS CUPS printing:
/// 1. If already detected (and `!force`), returns immediately.
/// 2. If a standalone archive URL is provided (`--url` or `PORTCONDUIT_GS_URL`),
///    downloads, optionally verifies SHA-256, and installs into `<runtime_root>/ghostscript/`.
/// 3. Otherwise, if Homebrew is present, runs `brew install ghostscript`.
/// 4. Otherwise returns guidance pointing to the official standalone macOS `.pkg`
///    installer (`https://pages.uoregon.edu/koch/`, installs `/usr/local/bin/gs`
///    without Terminal) or the standalone build workflow.
pub fn install_gs(
    archive_url: Option<&str>,
    expected_sha256: Option<&str>,
    dest_root: Option<&Path>,
    force: bool,
) -> Result<PathBuf, String> {
    if !force && let Some(existing) = detect_gs() {
        println!(
            "Ghostscript (PDF engine) already installed: {}",
            existing.display()
        );
        return Ok(existing);
    }

    let env_url = env::var("PORTCONDUIT_GS_URL").ok();
    let env_sha = env::var("PORTCONDUIT_GS_SHA256").ok();
    let use_builtin_default = archive_url.is_none()
        && env_url.is_none()
        && cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let url = archive_url
        .or(env_url.as_deref())
        .or(use_builtin_default.then_some(DEFAULT_GS_ARCHIVE_URL));
    let sha = expected_sha256
        .or(env_sha.as_deref())
        .or(use_builtin_default.then_some(DEFAULT_GS_ARCHIVE_SHA256));

    if let Some(url) = url {
        let root = dest_root
            .map(PathBuf::from)
            .unwrap_or_else(default_runtime_root);
        let target = root.join("ghostscript");
        let work = env::temp_dir().join(format!("portconduit-gs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).map_err(|e| format!("Failed creating temp dir: {e}"))?;

        let result = (|| -> Result<PathBuf, String> {
            let archive_path = work.join("ghostscript.tar");
            println!("Downloading standalone Ghostscript archive from {url}...");
            curl_download(url, &archive_path)?;

            if let Some(expected) = sha {
                let expected = expected.trim().to_ascii_lowercase();
                let actual = sha256_file(&archive_path)
                    .map_err(|e| format!("Failed hashing archive: {e}"))?;
                if actual != expected {
                    return Err(format!(
                        "SHA-256 mismatch for Ghostscript archive: expected {expected}, got {actual}"
                    ));
                }
                println!("Checksum verified ({actual})");
            }

            let extract_dir = work.join("extract");
            fs::create_dir_all(&extract_dir).map_err(|e| format!("mkdir extract failed: {e}"))?;
            let status = Command::new("tar")
                .arg("-xf")
                .arg(&archive_path)
                .arg("-C")
                .arg(&extract_dir)
                .status()
                .map_err(|e| format!("Failed running tar: {e}"))?;
            if !status.success() {
                return Err(format!("tar extraction failed ({status})"));
            }

            let found_gs = find_gs_inside_dir(&extract_dir).ok_or_else(|| {
                "Could not locate `bin/gs` or `gs` inside downloaded archive".to_string()
            })?;
            let src_dir = if found_gs
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|n| n == "bin")
            {
                found_gs
                    .parent()
                    .and_then(|p| p.parent())
                    .unwrap_or(&extract_dir)
                    .to_path_buf()
            } else {
                let staged = work.join("staged");
                fs::create_dir_all(staged.join("bin"))
                    .map_err(|e| format!("Failed creating staged bin dir: {e}"))?;
                fs::copy(&found_gs, staged.join("bin/gs"))
                    .map_err(|e| format!("Failed staging gs binary: {e}"))?;
                staged
            };

            fs::create_dir_all(&root).map_err(|e| format!("Failed creating runtime root: {e}"))?;
            if target.exists() {
                fs::remove_dir_all(&target)
                    .map_err(|e| format!("Failed replacing old ghostscript dir: {e}"))?;
            }
            fs::rename(&src_dir, &target).or_else(|_| {
                let cp = Command::new("ditto")
                    .arg(&src_dir)
                    .arg(&target)
                    .status()
                    .map_err(|e| format!("Failed running ditto: {e}"))?;
                if cp.success() {
                    Ok(())
                } else {
                    Err(format!("ditto copy failed ({cp})"))
                }
            })?;

            let final_bin = target.join("bin/gs");
            if let Ok(meta) = fs::metadata(&final_bin) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&final_bin, perms);
            }
            println!(
                "Installed Ghostscript (PDF engine): {}",
                final_bin.display()
            );
            Ok(final_bin)
        })();

        let _ = fs::remove_dir_all(&work);
        return result;
    }

    if let Some(brew) = detect_brew() {
        println!(
            "Installing Ghostscript via Homebrew ({})...",
            brew.display()
        );
        let status = Command::new(&brew)
            .args(["install", "ghostscript"])
            .status()
            .map_err(|e| format!("Failed running brew install ghostscript: {e}"))?;
        if !status.success() {
            return Err(format!("`brew install ghostscript` failed ({status})"));
        }
        return detect_gs().ok_or_else(|| {
            "Homebrew finished, but `gs` was still not detected in standard paths.".to_string()
        });
    }

    Err(format!(
        "Ghostscript (`gs`) is not installed and Homebrew was not detected. \
         For a point-and-click macOS install without Terminal, download the standalone Ghostscript .pkg \
         from {OFFICIAL_MACOS_GS_PKG_PAGE} (installs /usr/local/bin/gs), or provide a standalone archive \
         via `portconduit runtime install-pdf --url <https-tarball>`."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sha256sums_correctly() {
        let sample = "\
162bc03d9062650d5b03cd20cae5e83ee545ae8db488d6d5ce61f9d26d7bf39e  PortCellar-v0.1.0-alpha.4-macos-lite.zip
c8f6478f730fd22df27c8a2c3d03abc8210d878d15ba5efa9d56a5566145c04d  cellar-wine-11.0-cx26.tar.xz
";
        assert_eq!(
            parse_sha256sums(sample, "cellar-wine-11.0-cx26.tar.xz").as_deref(),
            Some("c8f6478f730fd22df27c8a2c3d03abc8210d878d15ba5efa9d56a5566145c04d")
        );
        assert_eq!(parse_sha256sums(sample, "missing.tar.xz"), None);
    }
}
