// PortConduit MV3 Service Worker (general, module-driven router)
// Fetches active bridge routing rules dynamically from `portconduit native-host`
// (`modules/*/module.toml`), preferring Chrome Native Messaging (zero background
// server) with automatic localhost HTTP fallback per matched module.

const NATIVE_HOST_NAME = "org.portconduit.bridge";
const STORAGE_RULES_KEY = "portconduit_cached_rules";
const DYNAMIC_SCRIPT_IDS = ["portconduit-custom-main", "portconduit-custom-isolated"];

const BUILTIN_HOST_SUFFIXES = [".ac.kr", ".go.kr", ".webminwon.com", ".certpia.com"];

// Minimal built-in fallback rule used only when the native host is not registered
// yet and the user runs `portconduit serve` manually.
const FALLBACK_RULES = [
  {
    id: "digitalzone-reportx",
    name: "DigitalZone ICT_REPORTX",
    protocol: "digitalzone-sso",
    default_port: 65432,
    hosts: ["127.0.0.1", "localhost"],
    ports: [65432, 65433],
    paths: ["/SSO_ETC", "/SSO"],
  },
];

let activeRules = FALLBACK_RULES.slice();

let stats = {
  mode: "none",
  lastRequestAt: null,
  lastModule: null,
  lastError: null,
  requestCount: 0,
};

function isBuiltinSite(hostname) {
  const lower = String(hostname || "").toLowerCase();
  return BUILTIN_HOST_SUFFIXES.some(
    (suffix) => lower === suffix.slice(1) || lower.endsWith(suffix)
  );
}

function isCustomWebOriginPattern(pattern) {
  if (typeof pattern !== "string") return false;
  if (!pattern.startsWith("https://") && !pattern.startsWith("http://")) return false;
  if (
    pattern.startsWith("http://127.0.0.1/") ||
    pattern.startsWith("http://localhost/") ||
    pattern === "https://*/*" ||
    pattern === "http://*/*"
  ) {
    return false;
  }
  try {
    const parsed = new URL(pattern.replace(/\/\*$/, "/"));
    if (parsed.hostname === "127.0.0.1" || parsed.hostname === "localhost") return false;
    if (parsed.protocol === "https:" && isBuiltinSite(parsed.hostname)) return false;
    return true;
  } catch (_) {
    return false;
  }
}

async function syncDynamicContentScripts() {
  if (!chrome.scripting || !chrome.permissions) return [];
  let grantedOrigins = [];
  try {
    const all = await chrome.permissions.getAll();
    grantedOrigins = (all.origins || []).filter(isCustomWebOriginPattern);
  } catch (_) {
    return [];
  }

  try {
    const existing = await chrome.scripting.getRegisteredContentScripts({
      ids: DYNAMIC_SCRIPT_IDS,
    });
    if (existing.length > 0) {
      await chrome.scripting.unregisterContentScripts({
        ids: existing.map((s) => s.id),
      });
    }
  } catch (_) {}

  if (grantedOrigins.length > 0) {
    try {
      await chrome.scripting.registerContentScripts([
        {
          id: DYNAMIC_SCRIPT_IDS[0],
          matches: grantedOrigins,
          js: ["content_main.js"],
          runAt: "document_start",
          world: "MAIN",
          allFrames: true,
          persistAcrossSessions: true,
        },
        {
          id: DYNAMIC_SCRIPT_IDS[1],
          matches: grantedOrigins,
          js: ["content_isolated.js"],
          runAt: "document_start",
          world: "ISOLATED",
          allFrames: true,
          persistAcrossSessions: true,
        },
      ]);
    } catch (_) {}
  }

  return grantedOrigins;
}

function matchRule(rawUrl, rules) {
  let parsed;
  try {
    parsed = new URL(rawUrl);
  } catch (_) {
    return null;
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return null;
  }
  const port = Number(parsed.port || (parsed.protocol === "https:" ? 443 : 80));
  const hostLower = parsed.hostname.toLowerCase();
  const pathLower = parsed.pathname.toLowerCase();

  for (const rule of rules || []) {
    const hosts = Array.isArray(rule.hosts) && rule.hosts.length ? rule.hosts : ["127.0.0.1", "localhost"];
    const ports = Array.isArray(rule.ports) && rule.ports.length ? rule.ports : [rule.default_port];
    const paths = Array.isArray(rule.paths) && rule.paths.length ? rule.paths : ["/"];

    const hostOk = hosts.some((h) => String(h).toLowerCase() === hostLower);
    if (!hostOk) continue;
    const portOk = ports.some((p) => Number(p) === port);
    if (!portOk) continue;
    const pathOk = paths.some((prefix) => {
      const pref = String(prefix).toLowerCase();
      if (pref === "/") return true;
      return pathLower === pref || pathLower.startsWith(`${pref}/`);
    });
    if (pathOk) return rule;
  }
  return null;
}

function sendNative(payload) {
  return new Promise((resolve) => {
    if (!chrome.runtime || typeof chrome.runtime.sendNativeMessage !== "function") {
      resolve(null);
      return;
    }
    try {
      chrome.runtime.sendNativeMessage(NATIVE_HOST_NAME, payload, (response) => {
        if (chrome.runtime.lastError || !response) {
          resolve(null);
          return;
        }
        resolve(response);
      });
    } catch (_) {
      resolve(null);
    }
  });
}

async function loadCachedRules() {
  try {
    const stored = await chrome.storage.local.get(STORAGE_RULES_KEY);
    if (Array.isArray(stored[STORAGE_RULES_KEY]) && stored[STORAGE_RULES_KEY].length > 0) {
      activeRules = stored[STORAGE_RULES_KEY];
    }
  } catch (_) {}
}

async function syncRulesFromNative() {
  const resp = await sendNative({ type: "PORTCONDUIT_RULES" });
  if (resp && resp.ok && Array.isArray(resp.rules) && resp.rules.length > 0) {
    activeRules = resp.rules;
    try {
      await chrome.storage.local.set({ [STORAGE_RULES_KEY]: activeRules });
    } catch (_) {}
  }
  return activeRules;
}

function recordRequest(moduleId, mode) {
  stats.mode = mode;
  stats.lastRequestAt = new Date().toISOString();
  stats.lastModule = moduleId || null;
  stats.lastError = null;
  stats.requestCount += 1;
}

async function handleBridgeFetch(rawUrl, method = "GET") {
  await loadCachedRules();
  const matched = matchRule(rawUrl, activeRules);
  if (!matched) {
    return {
      ok: false,
      mode: "none",
      status: 0,
      statusText: "",
      body: "",
      headers: {},
      error: "URL does not match any active PortConduit bridge rule",
    };
  }

  // 1. Prefer Chrome Native Messaging (launches PortConduit on demand, no TCP port needed)
  const nativeResp = await sendNative({
    type: "PORTCONDUIT_BRIDGE_FETCH",
    url: rawUrl,
    method: method || "GET",
    module: matched.id,
  });
  if (nativeResp && typeof nativeResp.ok === "boolean") {
    if (nativeResp.ok) {
      recordRequest(nativeResp.module || matched.id, "native");
    } else if (nativeResp.error) {
      stats.lastError = nativeResp.error;
    }
    return nativeResp;
  }

  // 2. Fallback to localhost HTTP bridge on the matched module's default port
  const parsed = new URL(rawUrl);
  const fallbackPort = matched.default_port || Number(parsed.port);
  const targetUrl = `http://127.0.0.1:${fallbackPort}${parsed.pathname}${parsed.search}`;

  try {
    const resp = await fetch(targetUrl, {
      method: method || "GET",
      cache: "no-store",
    });
    const body = await resp.text();
    const headers = {};
    resp.headers.forEach((v, k) => {
      headers[k.toLowerCase()] = v;
    });

    recordRequest(matched.id, "http");
    return {
      ok: true,
      mode: "http",
      module: matched.id,
      status: resp.status,
      statusText: resp.statusText || String(resp.status),
      body,
      headers,
    };
  } catch (err) {
    stats.lastError = String(err && err.message ? err.message : err);
    return {
      ok: false,
      mode: "none",
      status: 0,
      statusText: "",
      body: "",
      headers: {},
      error: stats.lastError,
    };
  }
}

async function checkBridgeHealth() {
  const nativeHealth = await sendNative({ type: "PORTCONDUIT_HEALTH" });
  if (nativeHealth && typeof nativeHealth.running === "boolean") {
    stats.mode = "native";
    if (Array.isArray(nativeHealth.rules) && nativeHealth.rules.length > 0) {
      activeRules = nativeHealth.rules;
      try {
        await chrome.storage.local.set({ [STORAGE_RULES_KEY]: activeRules });
      } catch (_) {}
    }
    return {
      running: nativeHealth.running,
      hostConnected: Boolean(nativeHealth.host_connected ?? true),
      wineInstalled: Boolean(nativeHealth.wine_installed),
      mode: "native",
      status: nativeHealth.status || (nativeHealth.running ? 200 : 503),
      body: nativeHealth.body || "",
      modules: Array.isArray(nativeHealth.modules) ? nativeHealth.modules : activeRules,
      extensionId: chrome.runtime.id,
      stats,
    };
  }

  // Probe optional localhost HTTP fallback on the first known rule port
  await loadCachedRules();
  const probePort = (activeRules[0] && activeRules[0].default_port) || 65432;
  try {
    const resp = await fetch(`http://127.0.0.1:${probePort}/health`, { cache: "no-store" });
    const body = await resp.text();
    stats.mode = resp.ok ? "http" : "none";
    return {
      running: resp.ok,
      hostConnected: resp.ok,
      wineInstalled: resp.ok,
      mode: "http",
      status: resp.status,
      body: body.trim(),
      modules: activeRules,
      extensionId: chrome.runtime.id,
      stats,
    };
  } catch (err) {
    stats.mode = "none";
    return {
      running: false,
      hostConnected: false,
      wineInstalled: false,
      mode: "none",
      status: 0,
      body: String(err && err.message ? err.message : err),
      modules: activeRules,
      extensionId: chrome.runtime.id,
      stats,
    };
  }
}

chrome.runtime.onInstalled.addListener(() => {
  syncRulesFromNative();
  syncDynamicContentScripts();
});

chrome.runtime.onStartup.addListener(() => {
  syncRulesFromNative();
  syncDynamicContentScripts();
});

if (chrome.permissions) {
  chrome.permissions.onAdded.addListener(() => {
    syncDynamicContentScripts();
  });
  chrome.permissions.onRemoved.addListener(() => {
    syncDynamicContentScripts();
  });
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || typeof message !== "object") {
    return false;
  }

  if (message.type === "PORTCONDUIT_GET_RULES") {
    loadCachedRules()
      .then(() => syncRulesFromNative())
      .then((rules) => sendResponse({ ok: true, rules }));
    return true;
  }

  if (message.type === "PORTCONDUIT_SYNC_CUSTOM_ORIGINS") {
    syncDynamicContentScripts().then((origins) => sendResponse({ ok: true, origins }));
    return true;
  }

  if (message.type === "PORTCONDUIT_BRIDGE_FETCH") {
    handleBridgeFetch(message.url, message.method).then(sendResponse);
    return true;
  }

  if (message.type === "PORTCONDUIT_HEALTH") {
    checkBridgeHealth().then(sendResponse);
    return true;
  }

  return false;
});
