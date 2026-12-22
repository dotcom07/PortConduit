use crate::{manifest::ModuleManifest, prefix::spawn_exe, runtime::WineRuntime};
use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone)]
pub struct BridgeConfig {
    pub host: String,
    pub port: u16,
    pub runtime: WineRuntime,
    pub prefix: PathBuf,
    pub state_dir: PathBuf,
    pub module: ModuleManifest,
    pub sso_etc_code: u16,
    pub debug: bool,
}

impl BridgeConfig {
    pub fn target_ready(&self) -> bool {
        self.module.is_installed(&self.prefix)
    }

    /// Resolves the bundled `PortConduitRunner.app` helper next to the `portconduit` CLI.
    /// Launching Wine through this `LSFileQuarantineEnabled=false` LaunchServices bundle
    /// prevents Chrome's process-level quarantine flag (`LSFileQuarantineEnabled=true`) from
    /// propagating onto Wine/wineserver and triggering macOS Gatekeeper popups on Wine's
    /// internal `tmpmap-*` executable mapping files.
    fn find_runner_app() -> Option<PathBuf> {
        let exe = env::current_exe().ok()?;
        let exe_name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if exe_name == "PortConduitRunner" {
            return None;
        }
        let candidate = exe.parent()?.join("PortConduitRunner.app");
        candidate.is_dir().then_some(candidate)
    }

    /// Directly spawns the module executable via Wine in the current process context.
    pub fn launch_direct_with_param(&self, param: &str) -> Result<(), String> {
        let exe = self.module.executable_path(&self.prefix);
        if !exe.is_file() {
            return Err(format!(
                "Executable not found at {}. Run `portconduit setup {}` first.",
                exe.display(),
                self.module.id
            ));
        }
        let cwd = self.module.working_dir_path(&self.prefix);
        let log_file = self.state_dir.join(format!("{}_wine.log", self.module.id));
        let _child = spawn_exe(
            &self.runtime,
            &self.prefix,
            &exe,
            &[param.to_string()],
            cwd.as_deref(),
            self.module.app.dll_overrides.as_deref(),
            Some(&log_file),
        )?;
        Ok(())
    }

    pub fn launch_with_param(&self, param: &str) -> Result<(), String> {
        let exe = self.module.executable_path(&self.prefix);
        if !exe.is_file() {
            return Err(format!(
                "Executable not found at {}. Run `portconduit setup {}` first.",
                exe.display(),
                self.module.id
            ));
        }

        if cfg!(target_os = "macos")
            && let Some(runner_app) = Self::find_runner_app()
        {
            fs::create_dir_all(&self.state_dir).map_err(|e| {
                format!(
                    "Failed creating state dir {}: {e}",
                    self.state_dir.display()
                )
            })?;
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let param_file = self.state_dir.join(format!(
                ".launch_param_{}_{}.tmp",
                std::process::id(),
                nonce
            ));
            fs::write(&param_file, param)
                .map_err(|e| format!("Failed writing launch param file: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&param_file, fs::Permissions::from_mode(0o600));
            }

            let status = Command::new("/usr/bin/open")
                .args(["-n", "-g", "-a"])
                .arg(&runner_app)
                .args(["--args", "launch-bridge", "--module", &self.module.id])
                .arg("--param-file")
                .arg(&param_file)
                .arg("--wine")
                .arg(&self.runtime.wine_bin)
                .arg("--prefix")
                .arg(&self.prefix)
                .arg("--state-dir")
                .arg(&self.state_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| format!("Failed invoking /usr/bin/open for PortConduitRunner: {e}"))?;

            if status.success() {
                return Ok(());
            }
            let _ = fs::remove_file(&param_file);
            return Err(format!(
                "PortConduitRunner LaunchServices handoff failed ({status})"
            ));
        }

        self.launch_direct_with_param(param)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeResponse {
    pub status: u16,
    pub status_text: &'static str,
    pub body: String,
}

impl BridgeResponse {
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        let status_text = match status {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            500 => "Internal Server Error",
            503 => "Service Unavailable",
            _ => "OK",
        };
        Self {
            status,
            status_text,
            body: body.into(),
        }
    }
}

/// Percent-decodes URL bytes WITHOUT converting `+` into space so base64 payloads stay intact.
pub fn percent_decode_preserve_plus(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Splits a request target (full URL or path+query) into `(path, query_string)`.
pub fn split_path_and_query(raw: &str) -> (&str, &str) {
    let without_scheme = if let Some(rest) = raw
        .strip_prefix("http://")
        .or_else(|| raw.strip_prefix("https://"))
    {
        match rest.find('/') {
            Some(idx) => &rest[idx..],
            None => "/",
        }
    } else {
        raw
    };

    match without_scheme.split_once('?') {
        Some((p, q)) => (p, q),
        None => (without_scheme, ""),
    }
}

pub fn parse_query_map(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if query.is_empty() {
        return map;
    }
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        match part.split_once('=') {
            Some((k, v)) => {
                map.insert(
                    percent_decode_preserve_plus(k),
                    percent_decode_preserve_plus(v),
                );
            }
            None => {
                map.insert(percent_decode_preserve_plus(part), String::new());
            }
        }
    }
    map
}

/// Core protocol router shared by both the localhost HTTP bridge and Chrome Native Messaging host.
pub fn dispatch_bridge_request(cfg: &BridgeConfig, method: &str, target: &str) -> BridgeResponse {
    if method.eq_ignore_ascii_case("OPTIONS") {
        return BridgeResponse::new(200, "");
    }
    if !method.eq_ignore_ascii_case("GET") {
        return BridgeResponse::new(405, "405");
    }

    let (path, query) = split_path_and_query(target);
    let qs = parse_query_map(query);

    match path {
        "/health" => {
            if cfg.target_ready() {
                BridgeResponse::new(200, "ok")
            } else {
                BridgeResponse::new(503, format!("module `{}` not set up", cfg.module.id))
            }
        }
        "/SSO_ETC" => {
            if qs.contains_key("CLOSE")
                || qs.contains_key("ISPROGRAM")
                || qs.contains_key("ISFONTSNAME")
                || qs.contains_key("ISFONTSFILE")
            {
                return BridgeResponse::new(200, "200");
            }
            BridgeResponse::new(cfg.sso_etc_code, cfg.sso_etc_code.to_string())
        }
        "/SSO" => {
            let Some(param) = qs.get("PARAM").filter(|p| !p.is_empty()) else {
                return BridgeResponse::new(401, "401");
            };

            if let Some(bridge_spec) = &cfg.module.bridge
                && !bridge_spec.allowed_schemes.is_empty()
            {
                let scheme_ok = bridge_spec.allowed_schemes.iter().any(|scheme| {
                    param
                        .to_ascii_lowercase()
                        .starts_with(&format!("{}:", scheme.to_ascii_lowercase()))
                });
                if !scheme_ok {
                    return BridgeResponse::new(403, "403");
                }
            }

            if cfg.debug {
                let _ = fs::create_dir_all(&cfg.state_dir);
                let _ = fs::write(cfg.state_dir.join("last_param.txt"), param);
            }

            match cfg.launch_with_param(param) {
                Ok(()) => BridgeResponse::new(200, "200"),
                Err(err) => {
                    eprintln!("[portconduit] launch error: {err}");
                    BridgeResponse::new(500, "500")
                }
            }
        }
        _ => BridgeResponse::new(404, "404"),
    }
}

fn handle_client(mut stream: TcpStream, cfg: Arc<BridgeConfig>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() || request_line.is_empty() {
        return;
    }

    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if line == "\r\n" || line == "\n" => break,
            Ok(_) => {}
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (path, query) = split_path_and_query(target);
    eprintln!(
        "[portconduit] {} {} (module={}, query_len={})",
        method,
        path,
        cfg.module.id,
        query.len()
    );

    // If the user has not installed the module's EXE yet, close /SSO_ETC without an HTTP
    // response so the portal sees "not installed" and downloads its official installer.
    if path == "/SSO_ETC" && !cfg.target_ready() {
        return;
    }

    let resp = dispatch_bridge_request(&cfg, method, target);
    let body_bytes = resp.body.as_bytes();
    let header = format!(
        "HTTP/1.1 {} {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: *\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n",
        resp.status,
        resp.status_text,
        body_bytes.len()
    );

    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body_bytes);
    let _ = stream.flush();
}

/// Runs the blocking localhost HTTP bridge server (default `127.0.0.1:65432`).
pub fn serve_http(cfg: BridgeConfig) -> Result<(), String> {
    let addr = format!("{}:{}", cfg.host, cfg.port);
    let listener = TcpListener::bind(&addr).map_err(|e| format!("Failed to bind {addr}: {e}"))?;
    eprintln!("[portconduit] Listening on http://{addr}");
    eprintln!("[portconduit] MODULE={}", cfg.module.id);
    eprintln!("[portconduit] WINE_BIN={}", cfg.runtime.wine_bin.display());
    eprintln!("[portconduit] WINEPREFIX={}", cfg.prefix.display());
    eprintln!(
        "[portconduit] TARGET_READY={} DEBUG={}",
        cfg.target_ready(),
        cfg.debug
    );

    let shared = Arc::new(cfg);
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let c = Arc::clone(&shared);
                thread::spawn(move || handle_client(stream, c));
            }
            Err(e) => eprintln!("[portconduit] accept error: {e}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::load_module;

    fn test_cfg() -> BridgeConfig {
        BridgeConfig {
            host: "127.0.0.1".into(),
            port: 65432,
            runtime: WineRuntime::from_wine_bin(PathBuf::from("/nonexistent/wine")),
            prefix: PathBuf::from("/nonexistent/prefix"),
            state_dir: PathBuf::from("/nonexistent/state"),
            module: load_module("digitalzone-reportx", None).unwrap(),
            sso_etc_code: 401,
            debug: false,
        }
    }

    #[test]
    fn preserves_plus_in_base64_param() {
        assert_eq!(
            percent_decode_preserve_plus("dzreportx:abc+def%2Fghi%3D"),
            "dzreportx:abc+def/ghi="
        );
    }

    #[test]
    fn handles_sso_etc_scheme_guard_and_cors_preflight() {
        let cfg = test_cfg();
        assert_eq!(
            dispatch_bridge_request(&cfg, "GET", "/SSO_ETC"),
            BridgeResponse::new(401, "401")
        );
        assert_eq!(
            dispatch_bridge_request(&cfg, "GET", "http://127.0.0.1:65432/SSO_ETC?ISPROGRAM=1"),
            BridgeResponse::new(200, "200")
        );
        assert_eq!(
            dispatch_bridge_request(&cfg, "OPTIONS", "/SSO_ETC"),
            BridgeResponse::new(200, "")
        );
        assert_eq!(
            dispatch_bridge_request(&cfg, "GET", "/SSO"),
            BridgeResponse::new(401, "401")
        );
        assert_eq!(
            dispatch_bridge_request(&cfg, "GET", "/SSO?PARAM=evil:payload"),
            BridgeResponse::new(403, "403")
        );
        assert_eq!(
            dispatch_bridge_request(&cfg, "GET", "/health"),
            BridgeResponse::new(503, "module `digitalzone-reportx` not set up")
        );
    }
}
