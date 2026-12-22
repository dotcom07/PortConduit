use crate::paths::find_repo_root;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const BUILTIN_REPORTX_TOML: &str = include_str!("../modules/digitalzone-reportx/module.toml");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub installer: Option<InstallerSpec>,
    pub app: AppSpec,
    #[serde(default)]
    pub bridge: Option<BridgeSpec>,
    #[serde(default)]
    pub printer: Option<PrinterSpec>,
    #[serde(default)]
    pub patches: Vec<PatchStep>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallerSpec {
    /// Supported kinds: `inno-silent`, `copy-exe`, `wine-exe`
    pub kind: String,
    pub filename: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional substring in `C:\temp\setup.log` that signals core installation succeeded.
    #[serde(default)]
    pub stop_log_marker: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSpec {
    /// Relative path inside the Wine prefix (e.g. `drive_c/ProgramData/.../App.exe`).
    pub executable: String,
    /// Optional working directory relative to the Wine prefix.
    #[serde(default)]
    pub working_dir: Option<String>,
    /// Optional `WINEDLLOVERRIDES` string applied when launching this app.
    #[serde(default)]
    pub dll_overrides: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeSpec {
    /// Protocol adapter name (e.g. `digitalzone-sso`).
    pub protocol: String,
    #[serde(default = "default_bridge_port")]
    pub default_port: u16,
    /// Loopback ports intercepted by the browser extension and routed to this module.
    /// Defaults to `[default_port]` when omitted.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// Loopback hostnames matched by the browser extension (defaults to `["127.0.0.1", "localhost"]`).
    #[serde(default)]
    pub hosts: Vec<String>,
    /// URL path prefixes matched by the browser extension (defaults to `["/"]`).
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default = "default_sso_etc_status")]
    pub sso_etc_status: u16,
    #[serde(default)]
    pub allowed_schemes: Vec<String>,
}

impl BridgeSpec {
    pub fn effective_ports(&self) -> Vec<u16> {
        if self.ports.is_empty() {
            vec![self.default_port]
        } else {
            self.ports.clone()
        }
    }

    pub fn effective_hosts(&self) -> Vec<String> {
        if self.hosts.is_empty() {
            vec!["127.0.0.1".to_string(), "localhost".to_string()]
        } else {
            self.hosts.clone()
        }
    }

    pub fn effective_paths(&self) -> Vec<String> {
        if self.paths.is_empty() {
            vec!["/".to_string()]
        } else {
            self.paths.clone()
        }
    }

    /// Checks whether a full loopback URL (`http(s)://host:port/path...`) belongs to this bridge rule.
    pub fn matches_url(&self, raw_url: &str) -> bool {
        let rest = raw_url
            .strip_prefix("http://")
            .or_else(|| raw_url.strip_prefix("https://"));
        let Some(rest) = rest else {
            return false;
        };
        let (authority, path_and_query) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => match p.parse::<u16>() {
                Ok(n) => (h, n),
                Err(_) => return false,
            },
            None => return false,
        };
        let path = path_and_query.split('?').next().unwrap_or("/");

        let host_ok = self
            .effective_hosts()
            .iter()
            .any(|h| h.eq_ignore_ascii_case(host));
        let port_ok = self.effective_ports().contains(&port);
        let path_ok = self.effective_paths().iter().any(|prefix| {
            if prefix == "/" {
                return true;
            }
            let p_lower = path.to_ascii_lowercase();
            let pref_lower = prefix.to_ascii_lowercase();
            p_lower == pref_lower || p_lower.starts_with(&format!("{pref_lower}/"))
        });

        host_ok && port_ok && path_ok
    }
}

fn default_bridge_port() -> u16 {
    65432
}

fn default_sso_etc_status() -> u16 {
    401
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrinterSpec {
    /// Recommended printer mode: `none`, `pdf`, `cups`, `tcp`.
    #[serde(default = "default_printer_mode")]
    pub recommended: String,
    #[serde(default)]
    pub default_name: Option<String>,
    #[serde(default = "default_paper_size")]
    pub paper_size: String,
}

fn default_printer_mode() -> String {
    "none".to_string()
}

fn default_paper_size() -> String {
    "A4".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PatchStep {
    /// Extract PE files from an NSIS-2 Deflate installer inside the prefix (pure Rust, no 7zz).
    NsisExtract {
        source: String,
        target_dir: String,
        files: Vec<String>,
    },
    /// Download Microsoft VC6 redistributable and extract `mfc42.dll` via pure-Rust CAB reader.
    Vc6Mfc42 { url: String, target_dir: String },
    /// Register an OCX/DLL via `regsvr32 /s` and optionally verify a CLSID in `system.reg`.
    Regsvr32 {
        dll: String,
        #[serde(default)]
        verify_clsid: Option<String>,
    },
    /// Apply declarative Windows registry entries (`regedit`) inside the prefix.
    RegKeys {
        key: String,
        values: BTreeMap<String, String>,
    },
    /// Set a persistent Wine DLL override under `HKCU\Software\Wine\DllOverrides`.
    DllOverride { dll: String, mode: String },
}

impl ModuleManifest {
    pub fn executable_path(&self, prefix: &Path) -> PathBuf {
        prefix.join(&self.app.executable)
    }

    pub fn working_dir_path(&self, prefix: &Path) -> Option<PathBuf> {
        self.app
            .working_dir
            .as_ref()
            .map(|rel| prefix.join(rel))
            .or_else(|| self.executable_path(prefix).parent().map(Path::to_path_buf))
    }

    pub fn is_installed(&self, prefix: &Path) -> bool {
        self.executable_path(prefix).is_file()
    }

    pub fn summary_capabilities(&self) -> String {
        let mut caps = Vec::new();
        if let Some(b) = &self.bridge {
            caps.push(format!("bridge:{}", b.protocol));
        }
        if let Some(p) = &self.printer
            && p.recommended != "none"
        {
            caps.push(format!("printer:{}", p.recommended));
        }
        if !self.patches.is_empty() {
            caps.push(format!("patches:{}", self.patches.len()));
        }
        if caps.is_empty() {
            "plain-exe".to_string()
        } else {
            caps.join(", ")
        }
    }
}

fn valid_component(name: &str) -> bool {
    !name.trim().is_empty()
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

// Check manifest syntax only. Wine and installers can still follow symlinks.
fn check_drive_path(path: &str) -> Result<(), String> {
    if !path.starts_with("drive_c/") || !path.split('/').all(valid_component) {
        return Err(format!("Expected a path under drive_c, got `{path}`"));
    }
    Ok(())
}

pub fn parse_manifest(toml_str: &str) -> Result<ModuleManifest, String> {
    let manifest: ModuleManifest =
        toml::from_str(toml_str).map_err(|e| format!("Invalid module.toml: {e}"))?;
    if !valid_component(&manifest.id) || manifest.id.starts_with(['-', '.']) {
        return Err("Invalid module id".into());
    }
    if let Some(inst) = &manifest.installer {
        if !matches!(inst.kind.as_str(), "copy-exe" | "wine-exe" | "inno-silent") {
            return Err(format!("Unknown installer kind `{}`", inst.kind));
        }
        if !valid_component(&inst.filename) {
            return Err("Expected an installer filename without directories".into());
        }
    }
    check_drive_path(&manifest.app.executable)?;
    if let Some(dir) = &manifest.app.working_dir
        && dir != "drive_c"
    {
        check_drive_path(dir)?;
    }
    for patch in &manifest.patches {
        let target = match patch {
            PatchStep::NsisExtract {
                source,
                files,
                target_dir,
            } => {
                check_drive_path(source)?;
                if files.is_empty() || !files.iter().all(|name| valid_component(name)) {
                    return Err("Expected NSIS filenames without directories".into());
                }
                target_dir
            }
            PatchStep::Vc6Mfc42 { target_dir, .. } => target_dir,
            _ => continue,
        };
        if target != "sys32" && target != "drive_c" {
            check_drive_path(target)?;
        }
    }
    Ok(manifest)
}

/// Discovers all `modules/*/module.toml` definitions on disk, falling back to
/// bundled `Contents/Resources/modules` or built-in embedded manifests when
/// invoked outside a repository checkout.
pub fn discover_modules(modules_dir: Option<&Path>) -> Result<Vec<ModuleManifest>, String> {
    let dir = modules_dir
        .map(PathBuf::from)
        .or_else(|| find_repo_root().map(|r| r.join("modules")))
        .or_else(|| {
            std::env::current_exe().ok().and_then(|exe| {
                let mut cur = exe.parent();
                for _ in 0..6 {
                    let dir = cur?;
                    let bundled = dir.join("Resources/modules");
                    if bundled.is_dir() {
                        return Some(bundled);
                    }
                    cur = dir.parent();
                }
                None
            })
        });

    let mut manifests = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    if let Some(root) = dir
        && root.is_dir()
    {
        let entries = fs::read_dir(&root)
            .map_err(|e| format!("Failed reading modules dir {}: {e}", root.display()))?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path().join("module.toml")))
            .filter(|p| p.is_file())
            .collect();
        paths.sort();

        for path in paths {
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
            let manifest = parse_manifest(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
            if !ids.insert(manifest.id.to_lowercase()) {
                return Err(format!(
                    "Duplicate module id `{}` in {}",
                    manifest.id,
                    path.display()
                ));
            }
            manifests.push(manifest);
        }
    }

    if manifests.is_empty() {
        manifests.push(parse_manifest(BUILTIN_REPORTX_TOML)?);
    }

    Ok(manifests)
}

pub fn load_module(id: &str, modules_dir: Option<&Path>) -> Result<ModuleManifest, String> {
    let all = discover_modules(modules_dir)?;
    all.into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("Unknown module `{id}`. Run `portconduit modules list`."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_builtin_digitalzone_reportx_manifest() {
        let m = parse_manifest(BUILTIN_REPORTX_TOML).expect("valid reportx manifest");
        assert_eq!(m.id, "digitalzone-reportx");
        assert_eq!(m.patches.len(), 4);
        assert_eq!(m.bridge.as_ref().unwrap().protocol, "digitalzone-sso");
        assert_eq!(m.printer.as_ref().unwrap().recommended, "pdf");
    }

    #[test]
    fn parses_minimal_plain_exe_manifest() {
        let raw = r#"
id = "plain-tool"
name = "Plain Utility"

[app]
executable = "drive_c/Tools/tool.exe"
"#;
        let m = parse_manifest(raw).expect("valid plain manifest");
        assert!(m.bridge.is_none());
        assert!(m.printer.is_none());
        assert!(m.patches.is_empty());
        assert_eq!(m.summary_capabilities(), "plain-exe");
    }
}
