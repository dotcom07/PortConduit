import AppKit
import Foundation
import SwiftUI

enum UIInstallMode: String, CaseIterable, Identifiable {
    case interactive
    case silent

    var id: String { rawValue }
    var cliFlag: String { self == .interactive ? "--interactive" : "--silent" }

    func title(_ lang: AppLanguage) -> String {
        switch self {
        case .interactive: return lang.pick("Interactive Wizard", "설치 마법사 창")
        case .silent: return lang.pick("Silent (/VERYSILENT)", "자동 설치 (/VERYSILENT)")
        }
    }
}

enum UIPrinterMode: String, CaseIterable, Identifiable {
    case pdf
    case none
    case tcp
    case cups

    var id: String { rawValue }
    var cliValue: String {
        switch self {
        case .pdf: return "pdf"
        case .none: return "none"
        case .tcp: return "tcp"
        case .cups: return "cups"
        }
    }

    func title(_ lang: AppLanguage) -> String {
        switch self {
        case .pdf: return lang.pick("PDF Auto-Save", "PDF 자동 저장")
        case .none: return lang.pick("No Printer", "프린터 없음")
        case .tcp: return lang.pick("TCP 9100 (Advanced)", "TCP 9100 (고급)")
        case .cups: return lang.pick("Mac Printer", "실제 프린터")
        }
    }
}

struct PendingExeDrop: Identifiable {
    let id = UUID()
    let fileURL: URL
    let matchedModule: ModuleItem?
}

struct DetectedDownload: Identifiable {
    var id: String { module.id }
    let module: ModuleItem
    let fileURL: URL
}

@MainActor
final class AppState: ObservableObject {
    static let chromeWebStoreURL = URL(
        string: "https://chromewebstore.google.com/detail/ccocdilknjamilicicfelonicafkpjom"
    )!
    static let officialExtensionID = "ccocdilknjamilicicfelonicafkpjom"

    @Published var language: AppLanguage = AppLanguage.loadSaved() {
        didSet { language.save() }
    }

    @Published var runtime: RuntimeStatus?
    @Published var modules: [ModuleItem] = []
    @Published var containers: [ContainerItem] = []
    @Published var printerInfo: PrinterListResult?
    @Published var selectedPrinterContainer: String = "default"
    @Published var detectedDownloads: [DetectedDownload] = []
    @Published var pendingDrop: PendingExeDrop?

    @Published var isBusy = false
    @Published var busyLabel = ""
    @Published var logs: String = ""
    @Published var lastError: String?
    @Published var statusNotice: String?
    @Published var showActivityLog = false

    @Published var updateCheck: UpdateCheck?
    @Published var updateBannerDismissed = false
    @Published var isCheckingUpdate = false
    @Published var isStagingUpdate = false
    @Published var confirmAppUpdate = false

    @Published var httpBridgeProcess: Process?

    var appVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.1.0"
    }

    var isEnvironmentReady: Bool {
        guard let rt = runtime else { return false }
        return rt.wineInstalled && rt.gsInstalled && rt.isNativeHostInstalled && rt.isExtensionConnected
    }

    var isLocalSetupReady: Bool {
        guard let rt = runtime else { return false }
        return rt.wineInstalled && rt.gsInstalled && rt.isNativeHostInstalled
    }

    var isHttpBridgeRunning: Bool {
        httpBridgeProcess?.isRunning == true
    }

    func t(_ en: String, _ ko: String) -> String {
        language.pick(en, ko)
    }

    func appendLog(_ text: String) {
        logs.append(text)
        if logs.count > 40_000 {
            logs = String(logs.suffix(30_000))
        }
    }

    func refreshAll(clearError: Bool = false) async {
        if clearError {
            lastError = nil
        }
        async let rtOut = ConduitCLI.run(arguments: ["runtime", "status", "--json"])
        async let modOut = ConduitCLI.run(arguments: ["modules", "list", "--json"])
        async let cntOut = ConduitCLI.run(arguments: ["container", "list", "--json"])

        let (rt, mod, cnt) = await (rtOut, modOut, cntOut)
        let decoder = JSONDecoder()

        if rt.exitCode == 0, let data = rt.stdout.data(using: .utf8) {
            runtime = try? decoder.decode(RuntimeStatus.self, from: data)
        } else if !rt.stderr.isEmpty {
            lastError = rt.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        }

        if mod.exitCode == 0, let data = mod.stdout.data(using: .utf8) {
            modules = (try? decoder.decode([ModuleItem].self, from: data)) ?? []
        }

        if cnt.exitCode == 0, let data = cnt.stdout.data(using: .utf8) {
            containers = (try? decoder.decode([ContainerItem].self, from: data)) ?? []
            if !containers.contains(where: { $0.name == selectedPrinterContainer }),
               let first = containers.first
            {
                selectedPrinterContainer = first.name
            }
        }

        scanDownloadsForModules()
        await refreshPrinters()
    }

    /// Scans ~/Downloads for any known module installer that hasn't been installed yet.
    func scanDownloadsForModules() {
        let fm = FileManager.default
        let downloads = fm.homeDirectoryForCurrentUser.appendingPathComponent("Downloads")
        guard let entries = try? fm.contentsOfDirectory(
            at: downloads,
            includingPropertiesForKeys: [.contentModificationDateKey],
            options: [.skipsHiddenFiles]
        ) else {
            detectedDownloads = []
            return
        }

        var found: [DetectedDownload] = []
        for mod in modules where !mod.installed {
            guard let expected = mod.installerFilename?.lowercased(), !expected.isEmpty else {
                continue
            }
            if let match = entries.first(where: { $0.lastPathComponent.lowercased() == expected }) {
                found.append(DetectedDownload(module: mod, fileURL: match))
            }
        }
        detectedDownloads = found
    }

    func handleExeSelection(_ url: URL) {
        let lower = url.lastPathComponent.lowercased()
        guard lower.hasSuffix(".exe") else {
            lastError = t(
                "Please drop or select a Windows .exe file.",
                "Windows 설치 또는 실행 파일(.exe)을 선택해 주세요."
            )
            return
        }
        let matched = modules.first { mod in
            mod.installerFilename?.lowercased() == lower
        }
        pendingDrop = PendingExeDrop(fileURL: url, matchedModule: matched)
    }

    func refreshPrinters() async {
        let out = await ConduitCLI.run(arguments: [
            "printer", "list", "--prefix", selectedPrinterContainer, "--json",
        ])
        if out.exitCode == 0, let data = out.stdout.data(using: .utf8) {
            printerInfo = try? JSONDecoder().decode(PrinterListResult.self, from: data)
        }
    }

    @discardableResult
    private func executeCLI(label: String, arguments: [String]) async -> Bool {
        busyLabel = label
        appendLog("\n$ portconduit \(arguments.joined(separator: " "))\n")
        let res = await ConduitCLI.run(arguments: arguments) { chunk in
            Task { @MainActor in
                self.appendLog(chunk)
            }
        }
        if res.exitCode != 0 {
            let stderrMsg = res.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            let stdoutTail = res.stdout
                .split(whereSeparator: \.isNewline)
                .map { String($0).trimmingCharacters(in: .whitespaces) }
                .filter { !$0.isEmpty }
                .suffix(3)
                .joined(separator: " ")
            if !stderrMsg.isEmpty {
                lastError = stderrMsg
            } else if !stdoutTail.isEmpty {
                lastError = stdoutTail
            } else {
                lastError = "Command exited with code \(res.exitCode)"
            }
            showActivityLog = true
            appendLog("[exit \(res.exitCode)]\n")
            return false
        }
        appendLog("[done]\n")
        return true
    }

    func runAction(label: String, arguments: [String]) async {
        guard !isBusy else { return }
        isBusy = true
        lastError = nil
        statusNotice = nil
        _ = await executeCLI(label: label, arguments: arguments)
        isBusy = false
        busyLabel = ""
        await refreshAll()
    }

    /// One-click guided environment setup: WineCX + Ghostscript (if Homebrew) + Native Messaging.
    func prepareEnvironmentOneClick() async {
        guard !isBusy else { return }
        isBusy = true
        lastError = nil
        statusNotice = nil

        if runtime?.wineInstalled != true {
            let ok = await executeCLI(
                label: t("Installing WineCX runtime...", "Windows 실행 엔진(WineCX) 설치 중..."),
                arguments: ["runtime", "install"]
            )
            if !ok {
                isBusy = false
                busyLabel = ""
                await refreshAll()
                return
            }
        }

        if runtime?.gsInstalled != true {
            _ = await executeCLI(
                label: t("Installing PDF engine (Ghostscript)...", "PDF 저장 엔진(Ghostscript) 설치 중..."),
                arguments: ["runtime", "install-pdf"]
            )
        }

        if runtime?.isNativeHostInstalled != true {
            _ = await executeCLI(
                label: t("Connecting Chrome bridge...", "Chrome 브라우저 연결 중..."),
                arguments: ["native-host", "install"]
            )
        }

        isBusy = false
        busyLabel = ""
        await refreshAll()
    }

    /// Sets up a matched compatibility module (auto-installing Wine and connecting Chrome bridge if needed).
    func setupModuleOneClick(module: ModuleItem, exeURL: URL, interactive: Bool) async {
        guard !isBusy else { return }
        isBusy = true
        lastError = nil
        statusNotice = nil

        if runtime?.wineInstalled != true {
            let ok = await executeCLI(
                label: t("Installing WineCX runtime...", "Windows 실행 엔진(WineCX) 설치 중..."),
                arguments: ["runtime", "install"]
            )
            if !ok {
                isBusy = false
                busyLabel = ""
                await refreshAll()
                return
            }
        }

        let flag = interactive ? "--interactive" : "--silent"
        let ok = await executeCLI(
            label: t("Setting up \(module.name)...", "\(module.name) 설치 및 설정 중..."),
            arguments: ["setup", module.id, exeURL.path, flag]
        )

        if ok && module.hasBridge && runtime?.isNativeHostInstalled != true {
            _ = await executeCLI(
                label: t("Connecting Chrome bridge...", "Chrome 브라우저 연결 중..."),
                arguments: ["native-host", "install"]
            )
        }

        isBusy = false
        busyLabel = ""
        await refreshAll()

        if ok {
            if modules.first(where: { $0.id == module.id })?.installed == true {
                statusNotice = t(
                    "\(module.name) is ready! Reload your portal tab in Chrome to open or print.",
                    "\(module.name) 설치가 완료되었습니다! Chrome에서 증명서 페이지를 새로고침하면 바로 열람·출력됩니다."
                )
            } else {
                lastError = t(
                    "\(module.name) setup finished, but the executable was not detected. Check the log below.",
                    "\(module.name) 설치가 끝났지만 실행 파일이 확인되지 않았습니다. 아래 로그를 확인해 주세요."
                )
                showActivityLog = true
            }
        }
    }

    /// Installs or runs any general Windows .exe into the default container (or a chosen one).
    func handleGenericExe(
        exeURL: URL,
        runDirectly: Bool,
        enablePDF: Bool,
        interactive: Bool,
        containerName: String = "default"
    ) async {
        guard !isBusy else { return }
        isBusy = true
        lastError = nil
        statusNotice = nil

        if runtime?.wineInstalled != true {
            let ok = await executeCLI(
                label: t("Installing WineCX runtime...", "Windows 실행 엔진(WineCX) 설치 중..."),
                arguments: ["runtime", "install"]
            )
            if !ok {
                isBusy = false
                busyLabel = ""
                await refreshAll()
                return
            }
        }

        if runDirectly {
            var args = ["run", exeURL.path, "--prefix", containerName]
            if enablePDF {
                args += ["--with-printer", "pdf"]
            }
            _ = await executeCLI(
                label: t("Running \(exeURL.lastPathComponent)...", "\(exeURL.lastPathComponent) 실행 중..."),
                arguments: args
            )
        } else {
            let flag = interactive ? "--interactive" : "--silent"
            let printerVal = enablePDF ? "pdf" : "none"
            _ = await executeCLI(
                label: t("Installing \(exeURL.lastPathComponent)...", "\(exeURL.lastPathComponent) 설치 중..."),
                arguments: [
                    "install", exeURL.path,
                    "--prefix", containerName,
                    "--no-module",
                    flag,
                    "--printer", printerVal,
                ]
            )
        }

        isBusy = false
        busyLabel = ""
        await refreshAll()
    }

    func checkForUpdates(silent: Bool = false) async {
        guard !isCheckingUpdate else { return }
        isCheckingUpdate = true
        defer { isCheckingUpdate = false }

        let out = await ConduitCLI.run(arguments: ["update", "--check", "--json"])
        guard out.exitCode == 0, let data = out.stdout.data(using: .utf8),
              let check = try? JSONDecoder().decode(UpdateCheck.self, from: data)
        else {
            if !silent {
                let msg = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
                lastError = msg.isEmpty ? t("Failed checking for updates.", "업데이트 확인에 실패했습니다.") : msg
            }
            return
        }

        updateCheck = check
        if check.updateAvailable {
            updateBannerDismissed = false
            appendLog(t(
                "[update] New version available: \(check.currentVersion) -> \(check.latestTag)\n",
                "[업데이트] 새 버전이 있습니다: \(check.currentVersion) -> \(check.latestTag)\n"
            ))
        } else if !silent {
            appendLog(t(
                "[update] PortConduit \(check.currentVersion) is up to date (latest: \(check.latestTag)).\n",
                "[업데이트] 현재 최신 버전입니다 (\(check.currentVersion), 최신: \(check.latestTag)).\n"
            ))
        }
    }

    func installAppUpdate() async {
        guard !isBusy, !isStagingUpdate else { return }
        isStagingUpdate = true
        isBusy = true
        busyLabel = t("Downloading & verifying update...", "업데이트 다운로드 및 검증 중...")
        lastError = nil
        appendLog("\n$ portconduit update --stage --json\n")

        let out = await ConduitCLI.run(arguments: ["update", "--stage", "--json"])
        isStagingUpdate = false
        isBusy = false
        busyLabel = ""

        guard out.exitCode == 0, let data = out.stdout.data(using: .utf8),
              let staged = try? JSONDecoder().decode(StagedUpdate.self, from: data)
        else {
            let msg = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            lastError = msg.isEmpty ? t("Failed downloading update.", "업데이트 다운로드에 실패했습니다.") : msg
            appendLog("[update failed]\n")
            return
        }

        appendLog(t(
            "[update] Verified SHA-256 and code signature for \(staged.check.latestTag). Relaunching...\n",
            "[업데이트] \(staged.check.latestTag) SHA-256 및 서명 검증 완료. 앱을 재실행합니다...\n"
        ))
        ConduitCLI.installStagedUpdateAndRelaunch(staged)
        NSApplication.shared.terminate(nil)
    }

    func toggleHttpBridge() {
        if let proc = httpBridgeProcess, proc.isRunning {
            proc.terminate()
            httpBridgeProcess = nil
            appendLog("[stopped local HTTP bridge]\n")
            return
        }
        guard let bin = ConduitCLI.resolveBinary() else {
            lastError = "portconduit CLI binary not found."
            return
        }
        let proc = Process()
        proc.executableURL = bin
        proc.arguments = ["serve"]
        let pipe = Pipe()
        proc.standardError = pipe
        proc.standardOutput = pipe
        pipe.fileHandleForReading.readabilityHandler = { handle in
            let data = handle.availableData
            if data.isEmpty { return }
            if let txt = String(data: data, encoding: .utf8) {
                Task { @MainActor in
                    self.appendLog(txt)
                }
            }
        }
        do {
            try proc.run()
            httpBridgeProcess = proc
            appendLog("[started local HTTP bridge on http://127.0.0.1:65432]\n")
        } catch {
            lastError = "Failed starting HTTP bridge: \(error.localizedDescription)"
        }
    }

    func pickExeFile(title: String) -> URL? {
        let panel = NSOpenPanel()
        panel.title = title
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        panel.canChooseFiles = true
        panel.allowedContentTypes = []
        panel.directoryURL = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Downloads")
        return panel.runModal() == .OK ? panel.url : nil
    }

    func pickDirectory(title: String) -> URL? {
        let panel = NSOpenPanel()
        panel.title = title
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.directoryURL = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Desktop")
        return panel.runModal() == .OK ? panel.url : nil
    }
}
