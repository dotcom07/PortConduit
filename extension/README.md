# PortConduit Browser Extension (MV3)

A general, module-driven Chromium Manifest V3 extension that routes browser-to-localhost helper calls declared in **PortConduit** modules (`modules/*/module.toml`) via **Chrome Native Messaging** (zero background server, zero open TCP port), with automatic fallback to localhost HTTP when `portconduit serve` is running.

## Extensible by design

The extension is **not hardcoded to a single Windows app or website**:

- Each bridge-enabled module declares its own loopback `hosts`, `ports`, `paths`, `protocol`, and `allowed_schemes` inside `modules/<module-id>/module.toml`.
- When Chrome starts or loads a page, `extension/background.js` queries `portconduit native-host` (`PORTCONDUIT_RULES`) to receive the live rule table for **all** installed/available modules.
- Page hooks (`content_main.js` + `content_isolated.js`) strictly ignore normal web traffic and only intercept loopback requests (`127.0.0.1` / `localhost`) that match an active module rule.
- Adding a new Windows helper module in `modules/<new-app>/module.toml` automatically makes it routable through the same extension without changing extension code.

## Why use Chrome Native Messaging?

Modern Chromium browsers (Chrome 142+ / 158+) enforce **Local Network Access** prompts and **Mixed Content** blocking when an `https://` portal sends XHR/fetch requests or loads hidden `<iframe src="http://127.0.0.1:<port>/...">` calls.

With Chrome Native Messaging registered:

- **No persistent localhost TCP server** needs to stay running in Terminal.
- **No firewall, port conflict, Mixed Content, or Local Network Access** issues.
- Chrome spawns `portconduit native-host` on demand only when a page triggers a matched module route.

## Load in Chrome / Edge / Whale / Brave / Arc

1. Open `chrome://extensions` in Chrome.
2. Enable **Developer mode** (top-right toggle).
3. Click **Load unpacked** and select this `extension/` folder (or click **Reveal Extension Folder in Finder** in `PortConduit.app`).
4. Paste the 32-character Extension ID into `PortConduit.app` (**Modules & Browser** -> **Register Native Messaging**), or run:
   ```sh
   ./local/bin/portconduit native-host install --extension-id <YOUR_32_CHAR_EXTENSION_ID>
   ```
5. Click the **PortConduit Bridge** toolbar icon to inspect connected transport status and all discovered bridge modules.
