function updateStatus() {
  const dot = document.getElementById("dot");
  const statusText = document.getElementById("status-text");
  const modeEl = document.getElementById("mode");
  const probes = document.getElementById("probes");
  const launches = document.getElementById("launches");
  const help = document.getElementById("help");
  const nativeCmd = document.getElementById("native-cmd");

  chrome.runtime.sendMessage({ type: "PORTCONDUIT_HEALTH" }, (res) => {
    if (chrome.runtime.lastError || !res) {
      dot.className = "dot err";
      statusText.textContent = "Extension background worker unavailable.";
      modeEl.textContent = "error";
      help.style.display = "block";
      return;
    }

    const extId = res.extensionId || chrome.runtime.id || "<EXTENSION_ID>";
    nativeCmd.textContent = `portconduit native-host install --extension-id ${extId}`;

    if (res.running && res.mode === "native") {
      dot.className = "dot ok";
      statusText.textContent = "Connected via Chrome Native Messaging";
      modeEl.textContent = "Native Messaging";
      help.style.display = "none";
    } else if (res.running && res.mode === "http") {
      dot.className = "dot ok";
      statusText.textContent = "Connected via localhost HTTP (127.0.0.1:65432)";
      modeEl.textContent = "HTTP (65432)";
      help.style.display = "block";
    } else {
      dot.className = "dot err";
      statusText.textContent =
        res.mode === "native"
          ? "Host connected. Let the site download ICT_REPORTX_SETUP.exe, then run setup."
          : "PortConduit bridge is not connected.";
      modeEl.textContent = res.mode === "native" ? "Native (EXE setup needed)" : "Disconnected";
      if (res.mode === "native") {
        nativeCmd.textContent = "portconduit setup digitalzone-reportx ~/Downloads/ICT_REPORTX_SETUP.exe";
      }
      help.style.display = "block";
    }

    if (res.stats) {
      probes.textContent = String(res.stats.probeCount || 0);
      launches.textContent = String(res.stats.launchCount || 0);
    }
  });
}

document.getElementById("refresh").addEventListener("click", updateStatus);
updateStatus();
