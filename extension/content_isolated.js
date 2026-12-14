// PortConduit ISOLATED-world relay between page hook (content_main.js) and MV3 background.js

(() => {
  const REQ_CHANNEL = "__PORTCONDUIT_REQ__";
  const RESP_CHANNEL = "__PORTCONDUIT_RESP__";

  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || data.channel !== REQ_CHANNEL) return;
    if (typeof data.url !== "string" || typeof data.id !== "string") return;

    // Only forward DigitalZone REPORTX loopback URLs
    if (!/^https?:\/\/127\.0\.0\.1:6543[23]\/(SSO_ETC|SSO)(\?|$)/i.test(data.url)) {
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
