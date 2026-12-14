// PortConduit MAIN-world generic hook.
// Intercepts page-initiated XHR, fetch, and hidden iframe navigations that match
// active loopback bridge rules supplied by `portconduit native-host` (`modules/*/module.toml`),
// avoiding Chrome Mixed Content and Local Network Access blocks across all supported modules.

(() => {
  if (window.__PORTCONDUIT_BRIDGE_HOOKED__) return;
  window.__PORTCONDUIT_BRIDGE_HOOKED__ = true;

  const REQ_CHANNEL = "__PORTCONDUIT_REQ__";
  const RESP_CHANNEL = "__PORTCONDUIT_RESP__";
  const RULES_CHANNEL = "__PORTCONDUIT_RULES__";

  // Seeded with built-in module defaults so synchronous document_start requests
  // are never missed while the live rule table arrives from content_isolated.js.
  let activeRules = [
    {
      id: "digitalzone-reportx",
      default_port: 65432,
      hosts: ["127.0.0.1", "localhost"],
      ports: [65432, 65433],
      paths: ["/SSO_ETC", "/SSO"],
    },
  ];

  let seq = 0;
  const pending = new Map();

  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || typeof data !== "object") return;

    if (data.channel === RULES_CHANNEL && Array.isArray(data.rules) && data.rules.length > 0) {
      activeRules = data.rules;
      return;
    }

    if (data.channel !== RESP_CHANNEL) return;
    const resolve = pending.get(data.id);
    if (!resolve) return;
    pending.delete(data.id);
    resolve(data.payload);
  });

  function isTargetUrl(rawUrl) {
    if (typeof rawUrl !== "string") return false;
    // Fast pre-filter before URL parsing so normal web traffic has ~zero overhead
    if (
      !rawUrl.startsWith("http://127.0.0.1:") &&
      !rawUrl.startsWith("https://127.0.0.1:") &&
      !rawUrl.startsWith("http://localhost:") &&
      !rawUrl.startsWith("https://localhost:")
    ) {
      return false;
    }

    let parsed;
    try {
      parsed = new URL(rawUrl);
    } catch (_) {
      return false;
    }

    const hostLower = parsed.hostname.toLowerCase();
    const port = Number(parsed.port || (parsed.protocol === "https:" ? 443 : 80));
    const pathLower = parsed.pathname.toLowerCase();

    for (const rule of activeRules) {
      const hosts = Array.isArray(rule.hosts) && rule.hosts.length ? rule.hosts : ["127.0.0.1", "localhost"];
      const ports = Array.isArray(rule.ports) && rule.ports.length ? rule.ports : [rule.default_port];
      const paths = Array.isArray(rule.paths) && rule.paths.length ? rule.paths : ["/"];

      if (!hosts.some((h) => String(h).toLowerCase() === hostLower)) continue;
      if (!ports.some((p) => Number(p) === port)) continue;
      const pathOk = paths.some((prefix) => {
        const pref = String(prefix).toLowerCase();
        if (pref === "/") return true;
        return pathLower === pref || pathLower.startsWith(`${pref}/`);
      });
      if (pathOk) return true;
    }
    return false;
  }

  function bridgeFetch(url, method = "GET") {
    return new Promise((resolve) => {
      const id = `pc_${Date.now()}_${++seq}`;
      pending.set(id, resolve);
      window.postMessage(
        {
          channel: REQ_CHANNEL,
          id,
          url,
          method,
        },
        "*"
      );
      setTimeout(() => {
        if (pending.has(id)) {
          pending.delete(id);
          resolve({ ok: false, status: 0, statusText: "", body: "", headers: {}, error: "timeout" });
        }
      }, 10000);
    });
  }

  // 1. Hook XMLHttpRequest
  const origOpen = XMLHttpRequest.prototype.open;
  const origSend = XMLHttpRequest.prototype.send;
  const origGetHeader = XMLHttpRequest.prototype.getResponseHeader;
  const origGetAllHeaders = XMLHttpRequest.prototype.getAllResponseHeaders;

  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    if (isTargetUrl(url)) {
      this.__pcBridge = {
        method: String(method || "GET").toUpperCase(),
        url: String(url),
        readyState: 1,
        status: 0,
        statusText: "",
        responseText: "",
        headers: {},
      };
      for (const prop of ["readyState", "status", "statusText", "responseText", "response"]) {
        Object.defineProperty(this, prop, {
          configurable: true,
          get() {
            if (prop === "response") return this.__pcBridge.responseText;
            return this.__pcBridge[prop];
          },
        });
      }
      return;
    }
    this.__pcBridge = null;
    return origOpen.call(this, method, url, ...rest);
  };

  XMLHttpRequest.prototype.getResponseHeader = function (name) {
    if (this.__pcBridge) {
      return this.__pcBridge.headers[String(name).toLowerCase()] ?? null;
    }
    return origGetHeader.call(this, name);
  };

  XMLHttpRequest.prototype.getAllResponseHeaders = function () {
    if (this.__pcBridge) {
      return Object.entries(this.__pcBridge.headers)
        .map(([k, v]) => `${k}: ${v}`)
        .join("\r\n");
    }
    return origGetAllHeaders.call(this);
  };

  XMLHttpRequest.prototype.send = function (...args) {
    if (!this.__pcBridge) {
      return origSend.apply(this, args);
    }

    const state = this.__pcBridge;
    const xhr = this;

    bridgeFetch(state.url, state.method).then((res) => {
      state.readyState = 4;
      if (res && res.ok) {
        state.status = res.status;
        state.statusText = res.statusText || String(res.status);
        state.responseText = res.body || "";
        state.headers = res.headers || {};

        if (typeof xhr.onreadystatechange === "function") {
          try { xhr.onreadystatechange(new Event("readystatechange")); } catch (_) {}
        }
        xhr.dispatchEvent(new Event("readystatechange"));

        if (typeof xhr.onload === "function") {
          try { xhr.onload(new ProgressEvent("load")); } catch (_) {}
        }
        xhr.dispatchEvent(new ProgressEvent("load"));
      } else {
        state.status = 0;
        state.statusText = "";
        state.responseText = "";

        if (typeof xhr.onreadystatechange === "function") {
          try { xhr.onreadystatechange(new Event("readystatechange")); } catch (_) {}
        }
        xhr.dispatchEvent(new Event("readystatechange"));

        if (typeof xhr.onerror === "function") {
          try { xhr.onerror(new ProgressEvent("error")); } catch (_) {}
        }
        xhr.dispatchEvent(new ProgressEvent("error"));
      }

      if (typeof xhr.onloadend === "function") {
        try { xhr.onloadend(new ProgressEvent("loadend")); } catch (_) {}
      }
      xhr.dispatchEvent(new ProgressEvent("loadend"));
    });
  };

  // 2. Hook window.fetch
  const origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = function (input, init) {
      const url = typeof input === "string" ? input : input && input.url;
      if (isTargetUrl(url)) {
        const method = (init && init.method) || (input && input.method) || "GET";
        return bridgeFetch(url, method).then((res) => {
          if (!res || !res.ok) {
            throw new TypeError("PortConduit bridge unreachable");
          }
          return new Response(res.body, {
            status: res.status,
            statusText: res.statusText,
            headers: res.headers,
          });
        });
      }
      return origFetch.apply(this, arguments);
    };
  }

  // 3. Hook hidden iframe src updates
  const origSetAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) {
    if (
      this.tagName === "IFRAME" &&
      String(name).toLowerCase() === "src" &&
      isTargetUrl(String(value))
    ) {
      bridgeFetch(String(value), "GET");
      return origSetAttribute.call(this, "src", "about:blank");
    }
    return origSetAttribute.call(this, name, value);
  };

  const iframeSrcDesc = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, "src");
  if (iframeSrcDesc && iframeSrcDesc.set) {
    Object.defineProperty(HTMLIFrameElement.prototype, "src", {
      configurable: true,
      get: iframeSrcDesc.get,
      set(value) {
        if (isTargetUrl(String(value))) {
          bridgeFetch(String(value), "GET");
          return iframeSrcDesc.set.call(this, "about:blank");
        }
        return iframeSrcDesc.set.call(this, value);
      },
    });
  }
})();
