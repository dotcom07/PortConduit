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
        case .tcp: return lang.pick("TCP 9100 (EXE Bridge)", "TCP 9100 (EXE 연동)")
        case .cups: return lang.pick("macOS Physical Printer", "macOS 실제 프린터")
        }
    }
}

@MainActor
final class AppState: ObservableObject {
    @Published var language: AppLanguage = AppLanguage.loadSaved() {
        didSet { language.save() }
    }

    @Published var runtime: RuntimeStatus?
    @Published var modules: [ModuleItem] = []
    @Published var containers: [ContainerItem] = []
    @Published var printerInfo: PrinterListResult?
    @Published var selectedPrinterContainer: String = "digitalzone-reportx"

    @Published var isBusy = false
    @Published var busyLabel = ""
    @Published var logs: String = ""
    @Published var lastError: String?

    @Published var updateCheck: UpdateCheck?
    @Published var updateBannerDismissed = false
    @Published var isCheckingUpdate = false
    @Published var isStagingUpdate = false
    @Published var confirmAppUpdate = false

    @Published var httpBridgeProcess: Process?

    var appVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.1.0"
    }

    func t(_ en: String, _ ko: String) -> String {
        language.pick(en, ko)
    }

    var isHttpBridgeRunning: Bool {
        httpBridgeProcess?.isRunning == true
    }

    func appendLog(_ text: String) {
        logs.append(text)
        if logs.count > 40_000 {
            logs = String(logs.suffix(30_000))
        }
    }

    func refreshAll() async {
        lastError = nil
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

        await refreshPrinters()
    }

    func refreshPrinters() async {
        let out = await ConduitCLI.run(arguments: [
            "printer", "list", "--prefix", selectedPrinterContainer, "--json",
        ])
        if out.exitCode == 0, let data = out.stdout.data(using: .utf8) {
            printerInfo = try? JSONDecoder().decode(PrinterListResult.self, from: data)
        }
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

    func runAction(label: String, arguments: [String]) async {
        guard !isBusy else { return }
        isBusy = true
        busyLabel = label
        lastError = nil
        appendLog("\n$ portconduit \(arguments.joined(separator: " "))\n")

        let res = await ConduitCLI.run(arguments: arguments) { chunk in
            Task { @MainActor in
                self.appendLog(chunk)
            }
        }

        if res.exitCode != 0 {
            let msg = res.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            lastError = msg.isEmpty ? "Command exited with code \(res.exitCode)" : msg
            appendLog("[exit \(res.exitCode)]\n")
        } else {
            appendLog("[done]\n")
        }

        isBusy = false
        busyLabel = ""
        await refreshAll()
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
