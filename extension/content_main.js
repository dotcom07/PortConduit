// PortConduit MAIN-world hook for DigitalZone ICT_REPORTX pages.
// Intercepts page-initiated XHR, fetch, and hidden iframe navigations to
// 127.0.0.1:65432/65433 (/SSO_ETC, /SSO) and routes them through the MV3
// extension background service worker to avoid Chrome Mixed Content and
// Local Network Access blocks.

(() => {
  if (window.__PORTCONDUIT_REPORTX_HOOKED__) return;
  window.__PORTCONDUIT_REPORTX_HOOKED__ = true;

  const REQ_CHANNEL = "__PORTCONDUIT_REQ__";
  const RESP_CHANNEL = "__PORTCONDUIT_RESP__";
  const TARGET_RE = /^https?:\/\/127\.0\.0\.1:6543[23]\/(SSO_ETC|SSO)(\?|$)/i;

  let seq = 0;
  const pending = new Map();

  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || data.channel !== RESP_CHANNEL) return;
    const resolve = pending.get(data.id);
    if (!resolve) return;
    pending.delete(data.id);
    resolve(data.payload);
  });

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
      // Safety timeout so polling never hangs indefinitely
      setTimeout(() => {
        if (pending.has(id)) {
          pending.delete(id);
          resolve({ ok: false, status: 0, statusText: "", body: "", headers: {}, error: "timeout" });
        }
      }, 10000);
    });
  }

  function isTargetUrl(url) {
    return typeof url === "string" && TARGET_RE.test(url);
  }

  // 1. Hook XMLHttpRequest (used by jQuery $.ajax for /SSO_ETC polling)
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

  // 2. Hook window.fetch as well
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

  // 3. Hook hidden iframe src updates (used by reportx.js showReport -> /SSO?PARAM=...)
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
