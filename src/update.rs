use crate::{
    paths::{default_state_root, home_dir},
    runtime::{parse_sha256sums, sha256_file},
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const APP_BUNDLE_ID: &str = "org.portconduit.PortConduit";
pub const APP_NAME: &str = "PortConduit.app";
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/dotcom07/PortConduit/releases?per_page=10";
const MAX_CHECKSUMS_BYTES: u64 = 1024 * 1024;
const MAX_APP_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateOptions {
    pub include_prereleases: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_path: Option<PathBuf>,
    pub force: bool,
}

impl Default for UpdateOptions {
    fn default() -> Self {
        let ver = current_version();
        Self {
            include_prereleases: ver.contains('-'),
            app_path: None,
            force: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_tag: String,
    pub latest_version: String,
    pub update_available: bool,
    pub prerelease: bool,
    pub asset_name: String,
    pub download_url: String,
    pub checksums_url: String,
    pub release_url: String,
    pub release_notes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_path: Option<PathBuf>,
    pub in_place_supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedUpdate {
    pub check: UpdateCheck,
    pub stage_dir: PathBuf,
    pub staged_app: PathBuf,
    pub target_app: PathBuf,
    pub archive_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateReport {
    pub previous_version: String,
    pub updated_version: String,
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_app: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archive_sha256: Option<String>,
    pub status: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

/// Detects the `.app` bundle enclosing the current executable, if any.
pub fn enclosing_app_bundle() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let canon = fs::canonicalize(&exe).unwrap_or(exe);
    for ancestor in canon.ancestors() {
        if ancestor.file_name().and_then(|n| n.to_str()) == Some(APP_NAME)
            && ancestor.join("Contents/Info.plist").is_file()
        {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn read_plist_key(app: &Path, key: &str) -> Option<String> {
    let info = app.join("Contents/Info");
    let out = Command::new("/usr/bin/defaults")
        .args(["read"])
        .arg(&info)
        .arg(key)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!val.is_empty()).then_some(val)
}

/// Returns the installed version string, preferring `Contents/Info.plist`
/// `CFBundleShortVersionString` when running from `PortConduit.app`.
pub fn current_version() -> String {
    if let Some(app) = enclosing_app_bundle()
        && let Some(ver) = read_plist_key(&app, "CFBundleShortVersionString")
    {
        return ver;
    }
    if let Some(v) = option_env!("PORTCONDUIT_BUILD_VERSION")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    env!("CARGO_PKG_VERSION").to_string()
}

fn is_portconduit_bundle(app: &Path) -> bool {
    read_plist_key(app, "CFBundleIdentifier").as_deref() == Some(APP_BUNDLE_ID)
}

fn resolve_app_path(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(app) = enclosing_app_bundle() {
        return Some(app);
    }
    let system_app = PathBuf::from("/Applications").join(APP_NAME);
    if system_app.is_dir() && is_portconduit_bundle(&system_app) {
        return Some(system_app);
    }
    if let Some(home) = home_dir() {
        let user_app = home.join("Applications").join(APP_NAME);
        if user_app.is_dir() && is_portconduit_bundle(&user_app) {
            return Some(user_app);
        }
    }
    None
}

fn is_writable_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".portconduit-write-test-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn fetch_https_text(url: &str) -> Result<String, String> {
    let out = Command::new("/usr/bin/curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--max-time",
            "15",
            "--max-filesize",
            &MAX_CHECKSUMS_BYTES.to_string(),
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: PortConduit-Updater",
            url,
        ])
        .output()
        .map_err(|e| format!("Failed invoking curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Failed checking releases ({}): {err}", out.status));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

fn download_https_file(url: &str, max_bytes: u64, dest: &Path) -> Result<(), String> {
    let status = Command::new("/usr/bin/curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--retry",
            "2",
            "--max-time",
            "180",
            "--max-filesize",
            &max_bytes.to_string(),
            "-H",
            "User-Agent: PortConduit-Updater",
            "--output",
        ])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("Failed invoking curl: {e}"))?;
    if !status.success() {
        return Err(format!("Download failed ({status}): {url}"));
    }
    Ok(())
}

pub fn select_latest_release_from_json(
    raw_json: &str,
    current_ver: &str,
    options: &UpdateOptions,
) -> Result<UpdateCheck, String> {
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid release API JSON: {e}"))?;

    let mut candidates: Vec<&GitHubRelease> = releases
        .iter()
        .filter(|r| !r.draft && r.tag_name.starts_with('v'))
        .filter(|r| options.include_prereleases || !r.prerelease)
        .collect();

    if candidates.is_empty() {
        return Err("No matching GitHub Releases found for PortConduit.".into());
    }

    candidates.sort_by(|a, b| compare_versions(&b.tag_name, &a.tag_name));

    let chosen = candidates
        .into_iter()
        .find(|r| {
            let asset_name = format!("PortConduit-{}-macos-arm64.zip", r.tag_name);
            r.assets.iter().any(|a| a.name == asset_name)
                && r.assets.iter().any(|a| a.name == "SHA256SUMS.txt")
        })
        .ok_or_else(|| {
            "No release contains both PortConduit-<tag>-macos-arm64.zip and SHA256SUMS.txt."
                .to_string()
        })?;

    let latest_tag = chosen.tag_name.clone();
    let latest_version = latest_tag
        .strip_prefix('v')
        .unwrap_or(&latest_tag)
        .to_string();
    let asset_name = format!("PortConduit-{latest_tag}-macos-arm64.zip");
    let download_url = chosen
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| format!("Asset {asset_name} missing from release {latest_tag}"))?;
    let checksums_url = chosen
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| format!("SHA256SUMS.txt missing from release {latest_tag}"))?;

    let update_available = compare_versions(&latest_version, current_ver) == Ordering::Greater;
    let app_path = resolve_app_path(options.app_path.as_deref());
    let in_place_supported = app_path
        .as_ref()
        .and_then(|p| p.parent())
        .is_some_and(is_writable_dir);

    Ok(UpdateCheck {
        current_version: current_ver.to_string(),
        latest_tag,
        latest_version,
        update_available,
        prerelease: chosen.prerelease,
        asset_name,
        download_url,
        checksums_url,
        release_url: chosen.html_url.clone(),
        release_notes: chosen.body.clone().unwrap_or_default(),
        app_path,
        in_place_supported,
    })
}

pub fn check_for_updates(options: &UpdateOptions) -> Result<UpdateCheck, String> {
    let url = env::var("PORTCONDUIT_RELEASES_API_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| RELEASES_API_URL.to_string());
    if !url.starts_with("https://") {
        return Err("Release API URL must use HTTPS.".into());
    }
    let json = fetch_https_text(&url)?;
    select_latest_release_from_json(&json, &current_version(), options)
}

fn verify_codesign(app: &Path) -> Result<(), String> {
    let status = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(app)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| format!("Failed invoking codesign: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Code signature verification failed for {} ({status})",
            app.display()
        ));
    }
    Ok(())
}

pub fn verify_app_bundle(app: &Path, expected_version: Option<&str>) -> Result<(), String> {
    if !app.is_dir() {
        return Err(format!("App bundle not found: {}", app.display()));
    }
    let id = read_plist_key(app, "CFBundleIdentifier")
        .ok_or_else(|| format!("Missing CFBundleIdentifier in {}", app.display()))?;
    if id != APP_BUNDLE_ID {
        return Err(format!(
            "Unexpected bundle identifier `{id}` (expected `{APP_BUNDLE_ID}`)"
        ));
    }
    if let Some(exp_ver) = expected_version {
        let actual_ver = read_plist_key(app, "CFBundleShortVersionString")
            .ok_or_else(|| format!("Missing CFBundleShortVersionString in {}", app.display()))?;
        let norm_exp = exp_ver.trim_start_matches('v');
        let norm_act = actual_ver.trim_start_matches('v');
        if norm_act != norm_exp {
            return Err(format!(
                "App version mismatch inside archive: expected `{norm_exp}`, got `{norm_act}`"
            ));
        }
    }
    verify_codesign(app)
}

fn is_app_running(app: &Path) -> bool {
    let needle = format!("{}/Contents/MacOS/", app.display());
    Command::new("/usr/bin/pgrep")
        .args(["-f", &needle])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn stage_update(options: &UpdateOptions) -> Result<StagedUpdate, String> {
    let check = check_for_updates(options)?;
    if !check.update_available && !options.force {
        return Err(format!(
            "PortConduit {} is already up to date (latest: {}).",
            check.current_version, check.latest_tag
        ));
    }
    let target_app = check.app_path.clone().ok_or_else(|| {
        "Could not locate an installed PortConduit.app to update. Use --app-path or run script/install.sh.".to_string()
    })?;
    if !check.download_url.starts_with("https://") || !check.checksums_url.starts_with("https://") {
        return Err("Release download URLs must use HTTPS.".into());
    }

    let updates_dir = default_state_root().join("cache/updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("Failed creating {}: {e}", updates_dir.display()))?;
    let safe_tag: String = check
        .latest_tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stage_dir = updates_dir.join(format!("{safe_tag}-{}", std::process::id()));
    if stage_dir.exists() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating {}: {e}", stage_dir.display()))?;

    let staged = (|| -> Result<StagedUpdate, String> {
        let sums_path = stage_dir.join("SHA256SUMS.txt");
        download_https_file(&check.checksums_url, MAX_CHECKSUMS_BYTES, &sums_path)?;
        let sums_text = fs::read_to_string(&sums_path)
            .map_err(|e| format!("Failed reading SHA256SUMS.txt: {e}"))?;
        let expected_sha = parse_sha256sums(&sums_text, &check.asset_name).ok_or_else(|| {
            format!(
                "{} is not listed in release SHA256SUMS.txt",
                check.asset_name
            )
        })?;

        let archive_path = stage_dir.join(&check.asset_name);
        download_https_file(&check.download_url, MAX_APP_ARCHIVE_BYTES, &archive_path)?;
        let actual_sha =
            sha256_file(&archive_path).map_err(|e| format!("Failed hashing archive: {e}"))?;
        if actual_sha != expected_sha {
            return Err(format!(
                "SHA-256 mismatch for {}: expected {expected_sha}, got {actual_sha}",
                check.asset_name
            ));
        }

        let unpacked_dir = stage_dir.join("unpacked");
        fs::create_dir_all(&unpacked_dir)
            .map_err(|e| format!("Failed creating {}: {e}", unpacked_dir.display()))?;
        let ditto_status = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&archive_path)
            .arg(&unpacked_dir)
            .status()
            .map_err(|e| format!("Failed invoking ditto: {e}"))?;
        if !ditto_status.success() {
            return Err(format!(
                "Failed unpacking {} (ditto exited {ditto_status})",
                check.asset_name
            ));
        }

        let staged_app = unpacked_dir.join(APP_NAME);
        verify_app_bundle(&staged_app, Some(&check.latest_version))?;
        let _ = fs::remove_file(&archive_path);

        Ok(StagedUpdate {
            check,
            stage_dir: stage_dir.clone(),
            staged_app,
            target_app,
            archive_sha256: actual_sha,
        })
    })();

    if staged.is_err() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    staged
}

pub fn apply_staged_update(
    staged: &StagedUpdate,
    check_running: bool,
) -> Result<UpdateReport, String> {
    verify_app_bundle(&staged.staged_app, Some(&staged.check.latest_version))?;
    if staged.target_app.exists() {
        if !is_portconduit_bundle(&staged.target_app) {
            return Err(format!(
                "{} exists and is not a PortConduit app bundle ({APP_BUNDLE_ID}).",
                staged.target_app.display()
            ));
        }
        if check_running && is_app_running(&staged.target_app) {
            return Err("PortConduit.app is currently running; quit it before updating.".into());
        }
    }

    let parent = staged
        .target_app
        .parent()
        .ok_or_else(|| "Invalid target app path.".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;

    let backup = staged.stage_dir.join("previous.app");
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    let had_previous = staged.target_app.exists();
    if had_previous {
        fs::rename(&staged.target_app, &backup)
            .map_err(|e| format!("Failed backing up existing app: {e}"))?;
    }

    let install_res = (|| -> Result<(), String> {
        let status = Command::new("/usr/bin/ditto")
            .arg(&staged.staged_app)
            .arg(&staged.target_app)
            .status()
            .map_err(|e| format!("Failed invoking ditto: {e}"))?;
        if !status.success() {
            return Err(format!(
                "Failed copying updated {APP_NAME} (ditto exited {status})"
            ));
        }
        verify_codesign(&staged.target_app)?;
        Ok(())
    })();

    if let Err(err) = install_res {
        let _ = fs::remove_dir_all(&staged.target_app);
        if had_previous && backup.exists() {
            let _ = fs::rename(&backup, &staged.target_app);
        }
        return Err(err);
    }

    // Keep ~/.local/bin/portconduit symlink pointing at the updated helper binary
    if let Some(home) = home_dir() {
        let bin_dir = home.join(".local/bin");
        let link = bin_dir.join("portconduit");
        let helper = staged.target_app.join("Contents/Helpers/portconduit");
        if helper.is_file() && fs::create_dir_all(&bin_dir).is_ok() {
            let _ = fs::remove_file(&link);
            let _ = std::os::unix::fs::symlink(&helper, &link);
        }
    }

    let _ = fs::remove_dir_all(&staged.stage_dir);
    Ok(UpdateReport {
        previous_version: staged.check.current_version.clone(),
        updated_version: staged.check.latest_version.clone(),
        tag: staged.check.latest_tag.clone(),
        target_app: Some(staged.target_app.clone()),
        archive_sha256: Some(staged.archive_sha256.clone()),
        status: "updated".into(),
    })
}

pub fn execute_update(options: &UpdateOptions) -> Result<UpdateReport, String> {
    let check = check_for_updates(options)?;
    if !check.update_available && !options.force {
        return Ok(UpdateReport {
            previous_version: check.current_version.clone(),
            updated_version: check.current_version,
            tag: check.latest_tag,
            target_app: check.app_path,
            archive_sha256: None,
            status: "up-to-date".into(),
        });
    }
    let staged = stage_update(options)?;
    apply_staged_update(&staged, true)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PreId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreId {
    Num(u64),
    Alpha(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreId::Num(a), PreId::Num(b)) => a.cmp(b),
            (PreId::Alpha(a), PreId::Alpha(b)) => a.cmp(b),
            (PreId::Num(_), PreId::Alpha(_)) => Ordering::Less,
            (PreId::Alpha(_), PreId::Num(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => self.prerelease.cmp(&other.prerelease),
                },
            )
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let (core, pre_opt) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p.split('+').next().unwrap_or(p))),
        None => (trimmed.split('+').next().unwrap_or(trimmed), None),
    };
    let mut nums = core.split('.');
    let major = nums.next()?.parse::<u64>().ok()?;
    let minor = nums.next()?.parse::<u64>().ok()?;
    let patch = nums.next()?.parse::<u64>().ok()?;
    if nums.next().is_some() {
        return None;
    }
    let prerelease = match pre_opt {
        Some(pre) if !pre.is_empty() => pre
            .split('.')
            .map(|id| match id.parse::<u64>() {
                Ok(n) => PreId::Num(n),
                Err(_) => PreId::Alpha(id.to_string()),
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    match (parse_semver(a), parse_semver(b)) {
        (Some(va), Some(vb)) => va.cmp(&vb),
        _ => a.trim_start_matches('v').cmp(b.trim_start_matches('v')),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_and_prereleases_correctly() {
        assert_eq!(
            compare_versions("v0.1.0-alpha.3", "0.1.0-alpha.2"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0-alpha.10", "0.1.0-alpha.9"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0", "0.1.0-alpha.9"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("v0.1.0-alpha.3", "0.1.0-alpha.3"),
            Ordering::Equal
        );
    }

    #[test]
    fn selects_latest_valid_release_from_json() {
        let sample = r#"[
            {
                "tag_name": "v0.1.0-alpha.4",
                "draft": true,
                "prerelease": true,
                "html_url": "https://example.com/draft",
                "assets": []
            },
            {
                "tag_name": "v0.1.0-alpha.3",
                "draft": false,
                "prerelease": true,
                "html_url": "https://github.com/dotcom07/PortConduit/releases/tag/v0.1.0-alpha.3",
                "body": "In-app updates",
                "assets": [
                    {"name": "PortConduit-v0.1.0-alpha.3-macos-arm64.zip", "browser_download_url": "https://github.com/dotcom07/PortConduit/releases/download/v0.1.0-alpha.3/PortConduit-v0.1.0-alpha.3-macos-arm64.zip"},
                    {"name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/dotcom07/PortConduit/releases/download/v0.1.0-alpha.3/SHA256SUMS.txt"}
                ]
            },
            {
                "tag_name": "v0.1.0-alpha.2",
                "draft": false,
                "prerelease": true,
                "html_url": "https://github.com/dotcom07/PortConduit/releases/tag/v0.1.0-alpha.2",
                "assets": [
                    {"name": "PortConduit-v0.1.0-alpha.2-macos-arm64.zip", "browser_download_url": "https://github.com/dotcom07/PortConduit/releases/download/v0.1.0-alpha.2/PortConduit-v0.1.0-alpha.2-macos-arm64.zip"},
                    {"name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/dotcom07/PortConduit/releases/download/v0.1.0-alpha.2/SHA256SUMS.txt"}
                ]
            }
        ]"#;

        let opts = UpdateOptions {
            include_prereleases: true,
            app_path: Some(PathBuf::from("/nonexistent/PortConduit.app")),
            force: false,
        };
        let check = select_latest_release_from_json(sample, "0.1.0-alpha.2", &opts).unwrap();
        assert_eq!(check.latest_tag, "v0.1.0-alpha.3");
        assert!(check.update_available);
        assert!(check.prerelease);
        assert_eq!(
            check.asset_name,
            "PortConduit-v0.1.0-alpha.3-macos-arm64.zip"
        );

        let up_to_date = select_latest_release_from_json(sample, "0.1.0-alpha.3", &opts).unwrap();
        assert!(!up_to_date.update_available);

        let stable_only = UpdateOptions {
            include_prereleases: false,
            app_path: None,
            force: false,
        };
        assert!(select_latest_release_from_json(sample, "0.1.0", &stable_only).is_err());
    }
}
