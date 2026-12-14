// PortConduit ISOLATED-world relay between page hook (content_main.js) and MV3 background.js.
// Syncs active loopback module rules from PortConduit native host and strictly enforces
// loopback-only forwarding.

(() => {
  const REQ_CHANNEL = "__PORTCONDUIT_REQ__";
  const RESP_CHANNEL = "__PORTCONDUIT_RESP__";
  const RULES_CHANNEL = "__PORTCONDUIT_RULES__";

  function pushRulesToMain(rules) {
    if (!Array.isArray(rules) || rules.length === 0) return;
    window.postMessage({ channel: RULES_CHANNEL, rules }, "*");
  }

  // Fetch live rules from background.js (which queries portconduit native-host)
  try {
    chrome.runtime.sendMessage({ type: "PORTCONDUIT_GET_RULES" }, (reply) => {
      if (chrome.runtime.lastError || !reply || !reply.ok) return;
      pushRulesToMain(reply.rules);
    });
  } catch (_) {}

  if (chrome.storage && chrome.storage.onChanged) {
    chrome.storage.onChanged.addListener((changes, area) => {
      if (area === "local" && changes.portconduit_cached_rules) {
        pushRulesToMain(changes.portconduit_cached_rules.newValue);
      }
    });
  }

  function isLoopbackUrl(rawUrl) {
    try {
      const u = new URL(rawUrl);
      return (
        (u.protocol === "http:" || u.protocol === "https:") &&
        (u.hostname === "127.0.0.1" || u.hostname === "localhost") &&
        Boolean(u.port)
      );
    } catch (_) {
      return false;
    }
  }

  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || data.channel !== REQ_CHANNEL) return;
    if (typeof data.url !== "string" || typeof data.id !== "string") return;

    // Never forward non-loopback URLs
    if (!isLoopbackUrl(data.url)) {
      return;
    }

    chrome.runtime.sendMessage(
      {
        type: "PORTCONDUIT_BRIDGE_FETCH",
        url: data.url,
        method: data.method || "GET",
      },
      (reply) => {
        const lastErr = chrome.runtime.lastError;
        const payload = lastErr
          ? { ok: false, status: 0, statusText: "", body: "", headers: {}, error: lastErr.message }
          : reply || { ok: false, status: 0, statusText: "", body: "", headers: {}, error: "No reply" };

        window.postMessage(
          {
            channel: RESP_CHANNEL,
            id: data.id,
            payload,
          },
          "*"
        );
      }
    );
  });
})();
