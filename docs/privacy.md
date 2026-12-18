# Privacy Policy — PortConduit Bridge

**Last updated:** December 2026

**PortConduit Bridge** is an open-source Chromium browser extension maintained as part of the [PortConduit](https://github.com/dotcom07/PortConduit) project.

## Data collection

PortConduit Bridge **does not collect, store, sell, or transmit any personal data, browsing history, credentials, certificate contents, or telemetry** to any external server or third party.

## How the extension works locally

- **Local-only routing**: The extension intercepts only loopback helper requests (`127.0.0.1` / `localhost`) on ports and paths declared by the user's locally installed PortConduit modules (`modules/*/module.toml`). All other web traffic is ignored and never inspected or modified.
- **Chrome Native Messaging**: Matched loopback requests are forwarded exclusively on the user's own Mac to the locally registered native host (`org.portconduit.bridge`, i.e. the user's local `portconduit` binary), or optionally to the user's local `http://127.0.0.1` fallback server if started manually by the user.
- **Local browser storage (`chrome.storage.local`)**: Stores only the cached module routing rules (loopback ports and path prefixes) synced from the local `portconduit` host. No browsing history or user documents are stored.
- **Optional site access**: Built-in site matches cover supported portal domains (`*.ac.kr`, `*.go.kr`, `*.webminwon.com`, `*.certpia.com`). Additional domains are accessed only when explicitly enabled by the user through the extension popup (`optional_host_permissions`).

## Open source & contact

The complete source code of PortConduit and PortConduit Bridge is publicly auditable at:
<https://github.com/dotcom07/PortConduit>

For privacy or security questions, please open an issue on the GitHub repository:
<https://github.com/dotcom07/PortConduit/issues>
