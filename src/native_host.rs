use crate::{
    bridge::{BridgeConfig, dispatch_bridge_request},
    paths::home_dir,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const NATIVE_HOST_NAME: &str = "org.portconduit.bridge";

#[derive(Debug, Deserialize)]
struct NativeRequest {
    #[serde(rename = "type")]
    req_type: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    method: Option<String>,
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

pub fn handle_native_payload(cfg: &BridgeConfig, raw: &[u8]) -> Value {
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

    match req.req_type.as_str() {
        "PORTCONDUIT_HEALTH" => {
            let ready = cfg.target_ready();
            json!({
                "running": ready,
                "mode": "native",
                "module": cfg.module.id,
                "status": if ready { 200 } else { 503 },
                "body": if ready { "ok" } else { "module not set up" },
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
            // If the user has not installed the module's EXE yet, report unreachable so the
            // portal naturally triggers its normal installer download flow into ~/Downloads/.
            if !cfg.target_ready() {
                return json!({
                    "ok": false,
                    "mode": "native",
                    "status": 0,
                    "statusText": "",
                    "body": "",
                    "headers": {},
                    "error": format!("Module `{}` is not installed yet.", cfg.module.id),
                });
            }
            let method = req.method.as_deref().unwrap_or("GET");
            let resp = dispatch_bridge_request(cfg, method, url);
            let mut headers = HashMap::new();
            headers.insert("content-type", "text/plain; charset=utf-8");
            json!({
                "ok": true,
                "mode": "native",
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
pub fn run_native_host(cfg: &BridgeConfig) -> Result<(), String> {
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
        let reply = handle_native_payload(cfg, &frame);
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
    if extension_ids.is_empty() {
        return Err("At least one Chrome extension ID is required (--extension-id <id>).".into());
    }
    for id in extension_ids {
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
        allowed_origins: extension_ids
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
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{manifest::load_module, runtime::WineRuntime};
    use std::io::Cursor;

    #[test]
    fn native_framing_reports_not_installed_until_exe_exists() {
        let cfg = BridgeConfig {
            host: "127.0.0.1".into(),
            port: 65432,
            runtime: WineRuntime::from_wine_bin(PathBuf::from("/nonexistent/wine")),
            prefix: PathBuf::from("/nonexistent/prefix"),
            state_dir: PathBuf::from("/nonexistent/state"),
            module: load_module("digitalzone-reportx", None).unwrap(),
            sso_etc_code: 401,
            debug: false,
        };

        let req = br#"{"type":"PORTCONDUIT_BRIDGE_FETCH","url":"http://127.0.0.1:65432/SSO_ETC","method":"GET"}"#;
        let mut wire = Vec::new();
        write_frame(&mut wire, req).unwrap();

        let mut reader = Cursor::new(wire);
        let decoded = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!(decoded, req);

        // When target EXE is not installed yet, native host reports ok=false/status=0
        // so the web portal triggers its normal installer download for the user.
        let reply = handle_native_payload(&cfg, &decoded);
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["status"], 0);
        assert_eq!(reply["mode"], "native");
    }
}
