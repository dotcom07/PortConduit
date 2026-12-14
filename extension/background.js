// PortConduit MV3 Service Worker
// Tries Chrome Native Messaging (org.portconduit.bridge) first — zero persistent
// localhost server required — and falls back to http://127.0.0.1:65432 if not registered.

const NATIVE_HOST_NAME = "org.portconduit.bridge";
const DEFAULT_BRIDGE_ORIGIN = "http://127.0.0.1:65432";

let stats = {
  mode: "none",
  lastCheckAt: null,
  lastLaunchAt: null,
  lastError: null,
  probeCount: 0,
  launchCount: 0,
};

function rewriteToLocalBridge(rawUrl) {
  const parsed = new URL(rawUrl);
  return `${DEFAULT_BRIDGE_ORIGIN}${parsed.pathname}${parsed.search}`;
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

function recordRequest(pathname, mode) {
  const now = new Date().toISOString();
  stats.mode = mode;
  stats.lastError = null;
  if (pathname === "/SSO_ETC") {
    stats.lastCheckAt = now;
    stats.probeCount += 1;
  } else if (pathname === "/SSO") {
    stats.lastLaunchAt = now;
    stats.launchCount += 1;
  }
}

async function handleBridgeFetch(rawUrl, method = "GET") {
  const targetUrl = rewriteToLocalBridge(rawUrl);
  const parsed = new URL(targetUrl);

  // 1. Prefer Chrome Native Messaging (launches PortConduit on demand, no TCP port needed)
  const nativeResp = await sendNative({
    type: "PORTCONDUIT_BRIDGE_FETCH",
    url: targetUrl,
    method: method || "GET",
  });
  if (nativeResp && typeof nativeResp.ok === "boolean") {
    if (nativeResp.ok) {
      recordRequest(parsed.pathname, "native");
    } else if (nativeResp.error) {
      stats.lastError = nativeResp.error;
    }
    return nativeResp;
  }

  // 2. Fallback to local HTTP bridge (http://127.0.0.1:65432)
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

    recordRequest(parsed.pathname, "http");
    return {
      ok: true,
      mode: "http",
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
    return {
      running: nativeHealth.running,
      mode: "native",
      status: nativeHealth.status || (nativeHealth.running ? 200 : 503),
      body: nativeHealth.body || "",
      extensionId: chrome.runtime.id,
      stats,
    };
  }

  try {
    const resp = await fetch(`${DEFAULT_BRIDGE_ORIGIN}/health`, { cache: "no-store" });
    const body = await resp.text();
    stats.mode = resp.ok ? "http" : "none";
    return {
      running: resp.ok,
      mode: "http",
      status: resp.status,
      body: body.trim(),
      extensionId: chrome.runtime.id,
      stats,
    };
  } catch (err) {
    stats.mode = "none";
    return {
      running: false,
      mode: "none",
      status: 0,
      body: String(err && err.message ? err.message : err),
      extensionId: chrome.runtime.id,
      stats,
    };
  }
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || typeof message !== "object") {
    return false;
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
