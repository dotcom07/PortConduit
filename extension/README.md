# PortConduit Browser Extension (MV3)

A lightweight Chromium Manifest V3 extension that routes DigitalZone `ICT_REPORTX` localhost calls (`127.0.0.1:65432` and `127.0.0.1:65433`) to **PortConduit** via **Chrome Native Messaging** (zero background server, zero open TCP port) with automatic fallback to `http://127.0.0.1:65432`.

## Why use the extension?

Modern Chrome (142+ / 158+) enforces **Local Network Access** prompts and **Mixed Content** blocking when an `https://` certificate portal sends XHR requests or loads a hidden `<iframe src="http://127.0.0.1:65432/SSO?...">`.

With Chrome Native Messaging enabled:

- **No persistent localhost TCP server** needs to stay running in Terminal.
- **No firewall, port conflict, Mixed Content, or Local Network Access** issues.
- Chrome spawns `portconduit native-host` on demand only when a certificate page requests `/SSO_ETC` or `/SSO`.

## Load in Chrome / Edge / Whale / Brave / Arc

1. Open `chrome://extensions` in Chrome.
2. Enable **Developer mode** (top-right toggle).
3. Click **Load unpacked** and select this `extension/` folder.
4. Click the **PortConduit Bridge** toolbar icon to copy the one-line Native Messaging registration command shown in the popup (with your extension ID already filled in):
   ```sh
   ./local/bin/portconduit native-host install --extension-id <YOUR_32_CHAR_EXTENSION_ID>
   ```
5. Click **Refresh Status** in the popup — it should show a green **Connected via Chrome Native Messaging** indicator.
6. Open your certificate viewing link (e.g. `https://icert.yonsei.ac.kr/...`) — `REPORTX.exe` launches automatically without leaving Terminal open.

*(Fallback: if you prefer not to register Native Messaging, run `portconduit serve` and the extension automatically uses `http://127.0.0.1:65432`.)*
