const BUILTIN_HOST_SUFFIXES = [".ac.kr", ".go.kr", ".webminwon.com", ".certpia.com"];

function isBuiltinSite(urlObj) {
  if (urlObj.protocol !== "https:") return false;
  const lower = urlObj.hostname.toLowerCase();
  return BUILTIN_HOST_SUFFIXES.some(
    (suffix) => lower === suffix.slice(1) || lower.endsWith(suffix)
  );
}

function renderModules(modules) {
  const section = document.getElementById("modules-section");
  const list = document.getElementById("modules-list");
  list.textContent = "";

  if (!Array.isArray(modules) || modules.length === 0) {
    section.style.display = "none";
    return;
  }

  section.style.display = "block";
  for (const mod of modules) {
    const row = document.createElement("div");
    row.className = "mod-item";

    const name = document.createElement("span");
    const ports = Array.isArray(mod.ports) ? mod.ports.join(",") : String(mod.default_port || "");
    name.textContent = `${mod.name || mod.id} (:${ports})`;

    const badge = document.createElement("span");
    const installed = Boolean(mod.installed);
    badge.className = `badge ${installed ? "ok" : "pending"}`;
    badge.textContent = installed ? "Ready" : "Setup Needed";

    row.appendChild(name);
    row.appendChild(badge);
    list.appendChild(row);
  }
}

async function updateSitePermissionSection() {
  const section = document.getElementById("site-section");
  const hostEl = document.getElementById("site-host");
  const badge = document.getElementById("site-badge");
  const btn = document.getElementById("site-toggle");

  let activeTab;
  try {
    const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
    activeTab = tabs && tabs[0];
  } catch (_) {
    section.style.display = "none";
    return;
  }

  if (!activeTab || !activeTab.url) {
    section.style.display = "none";
    return;
  }

  let parsed;
  try {
    parsed = new URL(activeTab.url);
  } catch (_) {
    section.style.display = "none";
    return;
  }

  if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
    section.style.display = "none";
    return;
  }

  section.style.display = "block";
  hostEl.textContent = parsed.hostname;

  if (isBuiltinSite(parsed)) {
    badge.className = "badge ok";
    badge.textContent = "Supported";
    btn.style.display = "none";
    return;
  }

  const originPattern = `${parsed.protocol}//${parsed.host}/*`;
  let granted = false;
  try {
    granted = await chrome.permissions.contains({ origins: [originPattern] });
  } catch (_) {}

  btn.style.display = "block";
  if (granted) {
    badge.className = "badge ok";
    badge.textContent = "Enabled";
    btn.className = "";
    btn.textContent = `Disable on ${parsed.hostname}`;
    btn.onclick = async () => {
      try {
        await chrome.permissions.remove({ origins: [originPattern] });
        chrome.runtime.sendMessage({ type: "PORTCONDUIT_SYNC_CUSTOM_ORIGINS" }, () => {
          updateSitePermissionSection();
        });
      } catch (_) {}
    };
  } else {
    badge.className = "badge pending";
    badge.textContent = "Not Enabled";
    btn.className = "primary";
    btn.textContent = `Enable Bridge on ${parsed.hostname}`;
    btn.onclick = async () => {
      try {
        const ok = await chrome.permissions.request({ origins: [originPattern] });
        if (ok) {
          chrome.runtime.sendMessage({ type: "PORTCONDUIT_SYNC_CUSTOM_ORIGINS" }, () => {
            if (activeTab.id) {
              chrome.tabs.reload(activeTab.id);
            }
            updateSitePermissionSection();
          });
        }
      } catch (_) {}
    };
  }
}

function updateStatus() {
  const dot = document.getElementById("dot");
  const statusText = document.getElementById("status-text");
  const modeEl = document.getElementById("mode");
  const requestsEl = document.getElementById("requests");
  const help = document.getElementById("help");
  const helpLabel = document.getElementById("help-label");
  const nativeCmd = document.getElementById("native-cmd");

  updateSitePermissionSection();

  chrome.runtime.sendMessage({ type: "PORTCONDUIT_HEALTH" }, (res) => {
    if (chrome.runtime.lastError || !res) {
      dot.className = "dot err";
      statusText.textContent = "Extension background worker unavailable.";
      modeEl.textContent = "Error";
      help.style.display = "block";
      return;
    }

    const extId = res.extensionId || chrome.runtime.id || "<EXTENSION_ID>";
    renderModules(res.modules);

    if (res.running && res.mode === "native") {
      dot.className = "dot ok";
      statusText.textContent = "Connected via Chrome Native Messaging";
      modeEl.textContent = "Native Messaging";
      help.style.display = "none";
    } else if (res.hostConnected && res.mode === "native") {
      dot.className = "dot warn";
      if (!res.wineInstalled) {
        statusText.textContent = "Host connected. Install WineCX runtime in PortConduit.app first.";
        modeEl.textContent = "Native (Wine needed)";
        helpLabel.textContent = "Install WineCX runtime (or click Install in PortConduit.app):";
        nativeCmd.textContent = "portconduit runtime install";
      } else {
        statusText.textContent = "Host connected. Download the site's installer and set it up in PortConduit.";
        modeEl.textContent = "Native (Module setup needed)";
        helpLabel.textContent = "Open PortConduit.app -> Modules & Browser, or run:";
        nativeCmd.textContent = "portconduit install ~/Downloads/<Installer>.exe";
      }
      help.style.display = "block";
    } else if (res.running && res.mode === "http") {
      dot.className = "dot ok";
      statusText.textContent = "Connected via localhost HTTP fallback";
      modeEl.textContent = "HTTP Fallback";
      helpLabel.textContent = "Optional: register Native Messaging (zero background server):";
      nativeCmd.textContent = `portconduit native-host install --extension-id ${extId}`;
      help.style.display = "block";
    } else {
      dot.className = "dot err";
      statusText.textContent = "PortConduit native host is not registered yet.";
      modeEl.textContent = "Disconnected";
      helpLabel.textContent = "Paste this Extension ID into PortConduit.app, or run:";
      nativeCmd.textContent = `portconduit native-host install --extension-id ${extId}`;
      help.style.display = "block";
    }

    if (res.stats) {
      requestsEl.textContent = String(res.stats.requestCount || 0);
    }
  });
}

document.getElementById("refresh").addEventListener("click", updateStatus);
updateStatus();
