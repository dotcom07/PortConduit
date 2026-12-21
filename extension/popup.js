const BUILTIN_HOST_SUFFIXES = [".ac.kr", ".go.kr", ".webminwon.com", ".certpia.com"];
const IS_KO = typeof navigator !== "undefined" && String(navigator.language || "").toLowerCase().startsWith("ko");

function t(en, ko) {
  return IS_KO ? ko : en;
}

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
    badge.textContent = installed ? t("Ready", "준비됨") : t("Setup Needed", "설치 필요");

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
      statusText.textContent = t(
        "Connected via Chrome Native Messaging",
        "PortConduit 앱과 정상 연결됨 (Native Messaging)"
      );
      modeEl.textContent = "Native Messaging";
      help.style.display = "none";
    } else if (res.hostConnected && res.mode === "native") {
      dot.className = "dot warn";
      if (!res.wineInstalled) {
        statusText.textContent = t(
          "Host connected. Click 'Set Up Automatically' on the Home tab of PortConduit.app.",
          "연결 완료! PortConduit 앱 홈 화면에서 '한 번에 준비하기'를 눌러주세요."
        );
        modeEl.textContent = t("Native (Setup needed)", "연결됨 (초기 설정 필요)");
        helpLabel.textContent = t(
          "Open PortConduit.app -> Home -> Set Up Automatically, or run:",
          "PortConduit 앱 → 홈 → '한 번에 준비하기' 또는 CLI:"
        );
        nativeCmd.textContent = "portconduit runtime install";
      } else {
        const pendingMod = Array.isArray(res.modules)
          ? res.modules.find((m) => !m.installed)
          : null;
        const installerName =
          (pendingMod && pendingMod.installer_filename) || "<Installer>.exe";
        statusText.textContent = t(
          "Host connected. Download the site's installer, then click 'Install Automatically' in PortConduit.app.",
          "연결 완료! 사이트에서 설치 파일을 내려받은 뒤 PortConduit 앱 홈에서 '한 번에 설치하기'를 눌러주세요."
        );
        modeEl.textContent = t("Native (App setup needed)", "연결됨 (앱 설치 필요)");
        helpLabel.textContent = t(
          "Open PortConduit.app -> Home (auto-detects ~/Downloads), or drop the .exe file:",
          "PortConduit 앱 → 홈(다운로드 자동 감지 / 드래그 앤 드롭), 또는 CLI:"
        );
        nativeCmd.textContent = `portconduit install ~/Downloads/${installerName}`;
      }
      help.style.display = "block";
    } else if (res.running && res.mode === "http") {
      dot.className = "dot ok";
      statusText.textContent = t(
        "Connected via localhost HTTP fallback",
        "로컬 HTTP 브릿지로 연결됨"
      );
      modeEl.textContent = "HTTP Fallback";
      helpLabel.textContent = t(
        "Optional: register Native Messaging (no background server needed):",
        "선택: Native Messaging 등록 (백그라운드 서버 불필요):"
      );
      nativeCmd.textContent = "portconduit native-host install";
      help.style.display = "block";
    } else {
      dot.className = "dot err";
      statusText.textContent = t(
        "PortConduit native host is not registered yet.",
        "PortConduit 앱과 아직 연결되지 않았습니다."
      );
      modeEl.textContent = t("Disconnected", "연결 안 됨");
      helpLabel.textContent = t(
        "Open PortConduit.app -> Home -> Set Up Automatically, or run:",
        "PortConduit 앱 → 홈 → '한 번에 준비하기'를 누르거나 터미널에서 실행:"
      );
      nativeCmd.textContent =
        extId === "ccocdilknjamilicicfelonicafkpjom"
          ? "portconduit native-host install"
          : `portconduit native-host install --extension-id ${extId}`;
      help.style.display = "block";
    }

    if (res.stats) {
      requestsEl.textContent = String(res.stats.requestCount || 0);
    }
  });
}

document.getElementById("refresh").addEventListener("click", updateStatus);
updateStatus();
