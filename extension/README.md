# PortConduit Browser Extension (MV3)

A general, module-driven Chromium Manifest V3 extension that routes browser-to-localhost helper calls declared in **PortConduit** modules (`modules/*/module.toml`) via **Chrome Native Messaging** (zero background server, zero open TCP port), with automatic fallback to localhost HTTP when `portconduit serve` is running.

## Extensible & least-privilege by design

The extension is **not hardcoded to a single Windows app or website**:

- Each bridge-enabled module declares its own loopback `hosts`, `ports`, `paths`, `protocol`, and `allowed_schemes` inside `modules/<module-id>/module.toml`.
- When Chrome starts or loads a page, `extension/background.js` queries `portconduit native-host` (`PORTCONDUIT_RULES`) to receive the live rule table for **all** installed/available modules.
- Built-in site matches cover common supported portal domains (`*.ac.kr`, `*.go.kr`, `*.webminwon.com`, `*.certpia.com`). For any other site, click the **PortConduit Bridge** toolbar icon and choose **Enable Bridge on `<domain>`** (uses MV3 `optional_host_permissions` + `chrome.scripting.registerContentScripts`).
- Page hooks (`content_main.js` + `content_isolated.js`) strictly ignore normal web traffic and only intercept loopback requests (`127.0.0.1` / `localhost`) matching an active module rule.

## Privacy

See [docs/privacy.md](../docs/privacy.md). PortConduit Bridge collects zero user data and makes zero external network requests.

## Load unpacked (local development / preview)

1. Open `chrome://extensions` in Chrome.
2. Enable **Developer mode** (top-right toggle).
3. Click **Load unpacked** and select this `extension/` folder (or click **Reveal Extension Folder in Finder** in `PortConduit.app`).
4. Paste the 32-character Extension ID into `PortConduit.app` (**Modules & Browser** -> **Register Native Messaging**), or run:
   ```sh
   portconduit native-host install --extension-id <YOUR_32_CHAR_EXTENSION_ID>
   ```
5. Click the **PortConduit Bridge** toolbar icon to inspect connected transport status and all discovered bridge modules.

## Package for Chrome Web Store

```sh
./script/package_cws.sh
```

This validates `manifest.json` limits, icon sizes, and JS syntax, then produces a store-ready upload archive (`manifest.json` at the ZIP root, excluding `README.md` and macOS metadata) in `local/dist/`.
