use crate::{
    bridge::{BridgeConfig, dispatch_bridge_request},
    manifest::ModuleManifest,
    paths::{default_prefix_for, home_dir},
    runtime::WineRuntime,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const NATIVE_HOST_NAME: &str = "org.portconduit.bridge";
pub const OFFICIAL_EXTENSION_ID: &str = "ccocdilknjamilicicfelonicafkpjom";
pub const CHROME_WEB_STORE_URL: &str =
    "https://chromewebstore.google.com/detail/ccocdilknjamilicicfelonicafkpjom";

#[derive(Debug, Clone)]
pub struct NativeRoute {
    pub module: ModuleManifest,
    pub prefix: PathBuf,
    pub port: u16,
    pub sso_etc_code: u16,
}

impl NativeRoute {
    pub fn target_ready(&self) -> bool {
        self.module.is_installed(&self.prefix)
    }

    pub fn matches_url(&self, url: &str) -> bool {
        self.module
            .bridge
            .as_ref()
            .is_some_and(|b| b.matches_url(url))
    }

    pub fn to_rule_json(&self) -> Value {
        let bridge = self.module.bridge.as_ref();
        let ports = bridge
            .map(|b| b.effective_ports())
            .unwrap_or_else(|| vec![self.port]);
        let hosts = bridge
            .map(|b| b.effective_hosts())
            .unwrap_or_else(|| vec!["127.0.0.1".into(), "localhost".into()]);
        let paths = bridge
            .map(|b| b.effective_paths())
            .unwrap_or_else(|| vec!["/".into()]);
        let protocol = bridge
            .map(|b| b.protocol.as_str())
            .unwrap_or("generic-http");

        json!({
            "id": self.module.id,
            "name": self.module.name,
            "installed": self.target_ready(),
            "installer_filename": self.module.installer.as_ref().map(|i| i.filename.as_str()),
            "protocol": protocol,
            "default_port": self.port,
            "hosts": hosts,
            "ports": ports,
            "paths": paths,
        })
    }
}

#[derive(Debug, Clone)]
pub struct NativeHostRouter {
    pub runtime: Option<WineRuntime>,
    pub state_dir: PathBuf,
    pub routes: Vec<NativeRoute>,
    pub debug: bool,
}

impl NativeHostRouter {
    /// Builds a router from all discovered bridge-enabled modules.
    pub fn from_modules(
        modules: Vec<ModuleManifest>,
        runtime: Option<WineRuntime>,
        state_dir: PathBuf,
        prefix_override: Option<&Path>,
        debug: bool,
    ) -> Self {
        let mut routes = Vec::new();
        for module in modules {
            let Some(bridge) = &module.bridge else {
                continue;
            };
            let prefix = prefix_override
                .map(PathBuf::from)
                .unwrap_or_else(|| default_prefix_for(&module.id));
            routes.push(NativeRoute {
                port: bridge.default_port,
                sso_etc_code: bridge.sso_etc_status,
                prefix,
                module,
            });
        }
        Self {
            runtime,
            state_dir,
            routes,
            debug,
        }
    }

    pub fn rule_list_json(&self) -> Vec<Value> {
        self.routes.iter().map(NativeRoute::to_rule_json).collect()
    }
}

#[derive(Debug, Deserialize)]
struct NativeRequest {
    #[serde(rename = "type")]
    req_type: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    module: Option<String>,
}

#[derive(Debug, Serialize)]
struct NativeManifest {
    name: &'static str,
    description: &'static str,
    path: String,
    #[serde(rename = "type")]
    host_type: &'static str,
    allowed_origins: Vec<String>,
}

/// Reads a single Chrome Native Messaging frame (4-byte LE length + UTF-8 JSON).
pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Native message exceeds 1 MiB limit",
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

/// Writes a single Chrome Native Messaging frame (4-byte LE length + UTF-8 JSON).
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Native message too large"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

const EXTENSION_SEEN_FILE: &str = "extension_last_seen.txt";

fn record_extension_handshake(state_dir: &Path) {
    let _ = fs::create_dir_all(state_dir);
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = fs::write(state_dir.join(EXTENSION_SEEN_FILE), format!("{secs}\n"));
}

/// Returns true only after the Chrome extension has actually communicated with
/// `portconduit native-host` (proving the extension is installed AND connected).
pub fn is_extension_connected(state_dir: &Path) -> bool {
    is_native_host_installed() && state_dir.join(EXTENSION_SEEN_FILE).is_file()
}

pub fn handle_native_payload(router: &NativeHostRouter, raw: &[u8]) -> Value {
    let req: NativeRequest = match serde_json::from_slice(raw) {
        Ok(r) => r,
        Err(e) => {
            return json!({
                "ok": false,
                "status": 400,
                "error": format!("Invalid JSON request: {e}"),
            });
        }
    };

    record_extension_handshake(&router.state_dir);

    match req.req_type.as_str() {
        "PORTCONDUIT_RULES" => {
            json!({
                "ok": true,
                "mode": "native",
                "wine_installed": router.runtime.is_some(),
                "rules": router.rule_list_json(),
            })
        }
        "PORTCONDUIT_HEALTH" => {
            let rules = router.rule_list_json();
            let wine_ok = router.runtime.is_some();
            let any_module_ready = router.routes.iter().any(NativeRoute::target_ready);
            let running = wine_ok && any_module_ready;
            let body = if !wine_ok {
                "wine runtime not installed"
            } else if !any_module_ready {
                "no bridge modules installed yet"
            } else {
                "ok"
            };
            json!({
                "running": running,
                "host_connected": true,
                "wine_installed": wine_ok,
                "mode": "native",
                "status": if running { 200 } else { 503 },
                "body": body,
                "modules": rules,
                "rules": router.rule_list_json(),
            })
        }
        "PORTCONDUIT_BRIDGE_FETCH" => {
            let Some(url) = req.url.as_deref() else {
                return json!({
                    "ok": false,
                    "status": 400,
                    "error": "Missing url field",
                });
            };

            let route = if let Some(explicit_id) = req.module.as_deref() {
                router.routes.iter().find(|r| r.module.id == explicit_id)
            } else {
                router.routes.iter().find(|r| r.matches_url(url))
            };

            let Some(route) = route else {
                return json!({
                    "ok": false,
                    "mode": "native",
                    "status": 404,
                    "statusText": "Not Found",
                    "body": "",
                    "headers": {},
                    "error": format!("No PortConduit module matches URL: {url}"),
                });
            };

            // If Wine or the matched module's EXE is not installed yet, report unreachable
            // so the portal naturally triggers its normal installer download flow.
            let Some(runtime) = router.runtime.clone() else {
                return json!({
                    "ok": false,
                    "mode": "native",
                    "module": route.module.id,
                    "status": 0,
                    "statusText": "",
                    "body": "",
                    "headers": {},
                    "error": "Wine runtime is not installed yet.",
                });
            };
            if !route.target_ready() {
                return json!({
                    "ok": false,
                    "mode": "native",
                    "module": route.module.id,
                    "status": 0,
                    "statusText": "",
                    "body": "",
                    "headers": {},
                    "error": format!("Module `{}` is not installed yet.", route.module.id),
                });
            }

            let cfg = BridgeConfig {
                host: "127.0.0.1".into(),
                port: route.port,
                runtime,
                prefix: route.prefix.clone(),
                state_dir: router.state_dir.clone(),
                module: route.module.clone(),
                sso_etc_code: route.sso_etc_code,
                debug: router.debug,
            };

            let method = req.method.as_deref().unwrap_or("GET");
            let resp = dispatch_bridge_request(&cfg, method, url);
            let mut headers = HashMap::new();
            headers.insert("content-type", "text/plain; charset=utf-8");
            json!({
                "ok": true,
                "mode": "native",
                "module": route.module.id,
                "status": resp.status,
                "statusText": resp.status_text,
                "body": resp.body,
                "headers": headers,
            })
        }
        other => json!({
            "ok": false,
            "status": 400,
            "error": format!("Unknown request type: {other}"),
        }),
    }
}

/// Runs the Chrome Native Messaging stdio loop (`portconduit native-host`).
pub fn run_native_host(router: &NativeHostRouter) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();

    loop {
        let Some(frame) = read_frame(&mut reader)
            .map_err(|e| format!("Failed reading native message frame: {e}"))?
        else {
            break;
        };
        let reply = handle_native_payload(router, &frame);
        let bytes = serde_json::to_vec(&reply)
            .map_err(|e| format!("Failed serializing native reply: {e}"))?;
        write_frame(&mut writer, &bytes)
            .map_err(|e| format!("Failed writing native message frame: {e}"))?;
    }
    Ok(())
}

fn browser_native_host_dirs() -> Vec<PathBuf> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let app_support = home.join("Library/Application Support");
    let candidates = [
        "Google/Chrome/NativeMessagingHosts",
        "Chromium/NativeMessagingHosts",
        "Microsoft Edge/NativeMessagingHosts",
        "BraveSoftware/Brave-Browser/NativeMessagingHosts",
        "Arc/User Data/NativeMessagingHosts",
        "Naver/Whale/NativeMessagingHosts",
    ];
    let mut dirs = Vec::new();
    for rel in candidates {
        let full = app_support.join(rel);
        if rel.starts_with("Google/Chrome/") || full.parent().is_some_and(|parent| parent.exists())
        {
            dirs.push(full);
        }
    }
    dirs
}

pub fn install_native_host(
    extension_ids: &[String],
    binary_path: &Path,
    state_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let owned_default;
    let effective_ids: &[String] = if extension_ids.is_empty() {
        owned_default = vec![OFFICIAL_EXTENSION_ID.to_string()];
        &owned_default
    } else {
        extension_ids
    };
    for id in effective_ids {
        if id.len() != 32 || !id.chars().all(|c| c.is_ascii_lowercase()) {
            return Err(format!(
                "Invalid Chrome extension ID `{id}` (expected 32 lowercase ASCII letters)."
            ));
        }
    }

    let abs_bin = fs::canonicalize(binary_path).unwrap_or_else(|_| binary_path.to_path_buf());
    fs::create_dir_all(state_dir)
        .map_err(|e| format!("Failed creating state dir {}: {e}", state_dir.display()))?;

    let wrapper_path = state_dir.join("portconduit-native-host.sh");
    let wrapper_script = format!(
        "#!/usr/bin/env bash\nexec {:?} native-host \"$@\"\n",
        abs_bin.to_string_lossy()
    );
    fs::write(&wrapper_path, wrapper_script)
        .map_err(|e| format!("Failed writing wrapper {}: {e}", wrapper_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&wrapper_path, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed chmod wrapper: {e}"))?;
    }

    let manifest = NativeManifest {
        name: NATIVE_HOST_NAME,
        description: "PortConduit native macOS bridge for launching Wine helper apps from Chromium extensions",
        path: wrapper_path.to_string_lossy().into_owned(),
        host_type: "stdio",
        allowed_origins: effective_ids
            .iter()
            .map(|id| format!("chrome-extension://{id}/"))
            .collect(),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed serializing manifest: {e}"))?;

    let mut installed = Vec::new();
    for dir in browser_native_host_dirs() {
        fs::create_dir_all(&dir).map_err(|e| format!("Failed creating {}: {e}", dir.display()))?;
        let dest = dir.join(format!("{NATIVE_HOST_NAME}.json"));
        fs::write(&dest, format!("{manifest_json}\n"))
            .map_err(|e| format!("Failed writing {}: {e}", dest.display()))?;
        installed.push(dest);
    }
    Ok(installed)
}

pub fn is_native_host_installed() -> bool {
    browser_native_host_dirs()
        .iter()
        .any(|dir| dir.join(format!("{NATIVE_HOST_NAME}.json")).is_file())
}

pub fn uninstall_native_host(state_dir: &Path) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    for dir in browser_native_host_dirs() {
        let dest = dir.join(format!("{NATIVE_HOST_NAME}.json"));
        if dest.exists() && fs::remove_file(&dest).is_ok() {
            removed.push(dest);
        }
    }
    let wrapper = state_dir.join("portconduit-native-host.sh");
    if wrapper.exists() && fs::remove_file(&wrapper).is_ok() {
        removed.push(wrapper);
    }
    let seen = state_dir.join(EXTENSION_SEEN_FILE);
    if seen.exists() {
        let _ = fs::remove_file(&seen);
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_manifest;
    use std::io::Cursor;

    #[test]
    fn native_framing_and_multi_module_rules_work_without_installed_exe() {
        let m1 = parse_manifest(
            r#"
id = "digitalzone-reportx"
name = "DigitalZone ICT_REPORTX"
[app]
executable = "drive_c/REPORTX/REPORTX.exe"
[bridge]
protocol = "digitalzone-sso"
default_port = 65432
ports = [65432, 65433]
paths = ["/SSO_ETC", "/SSO"]
allowed_schemes = ["dzreportx"]
"#,
        )
        .unwrap();
        let m2 = parse_manifest(
            r#"
id = "example-helper"
name = "Example Helper"
[app]
executable = "drive_c/Example/Helper.exe"
[bridge]
protocol = "digitalzone-sso"
default_port = 51234
ports = [51234]
paths = ["/PING"]
"#,
        )
        .unwrap();

        let router = NativeHostRouter::from_modules(
            vec![m1, m2],
            Some(WineRuntime::from_wine_bin(PathBuf::from(
                "/nonexistent/wine",
            ))),
            PathBuf::from("/nonexistent/state"),
            Some(Path::new("/nonexistent/prefix")),
            false,
        );

        let rules_req = br#"{"type":"PORTCONDUIT_RULES"}"#;
        let rules_reply = handle_native_payload(&router, rules_req);
        assert_eq!(rules_reply["ok"], true);
        assert_eq!(rules_reply["rules"].as_array().unwrap().len(), 2);

        let req = br#"{"type":"PORTCONDUIT_BRIDGE_FETCH","url":"http://127.0.0.1:65433/SSO_ETC","method":"GET"}"#;
        let mut wire = Vec::new();
        write_frame(&mut wire, req).unwrap();

        let mut reader = Cursor::new(wire);
        let decoded = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!(decoded, req);

        // Matched digitalzone-reportx by port 65433 + /SSO_ETC, and reported not installed yet.
        let reply = handle_native_payload(&router, &decoded);
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["status"], 0);
        assert_eq!(reply["module"], "digitalzone-reportx");

        // Unmatched port returns 404
        let bad = br#"{"type":"PORTCONDUIT_BRIDGE_FETCH","url":"http://127.0.0.1:9999/OTHER","method":"GET"}"#;
        let bad_reply = handle_native_payload(&router, bad);
        assert_eq!(bad_reply["status"], 404);
    }

    #[test]
    fn official_extension_id_is_valid_chrome_id() {
        assert_eq!(OFFICIAL_EXTENSION_ID.len(), 32);
        assert!(
            OFFICIAL_EXTENSION_ID
                .chars()
                .all(|c| c.is_ascii_lowercase())
        );
        assert!(CHROME_WEB_STORE_URL.ends_with(OFFICIAL_EXTENSION_ID));
    }
}
