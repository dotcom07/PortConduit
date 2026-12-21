import AppKit
import Foundation
import SwiftUI

enum UIInstallMode: String, CaseIterable, Identifiable {
    case interactive = "Interactive Wizard"
    case silent = "Silent (/VERYSILENT)"

    var id: String { rawValue }
    var cliFlag: String { self == .interactive ? "--interactive" : "--silent" }
}

enum UIPrinterMode: String, CaseIterable, Identifiable {
    case pdf = "PDF Auto-Save"
    case none = "No Printer"
    case tcp = "TCP 9100 (EXE Bridge)"
    case cups = "macOS Physical Printer"

    var id: String { rawValue }
    var cliValue: String {
        switch self {
        case .pdf: return "pdf"
        case .none: return "none"
        case .tcp: return "tcp"
        case .cups: return "cups"
        }
    }
}

@MainActor
final class AppState: ObservableObject {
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
                lastError = msg.isEmpty ? "Failed checking for updates." : msg
            }
            return
        }

        updateCheck = check
        if check.updateAvailable {
            updateBannerDismissed = false
            appendLog("[update] New version available: \(check.currentVersion) -> \(check.latestTag)\n")
        } else if !silent {
            appendLog("[update] PortConduit \(check.currentVersion) is up to date (latest: \(check.latestTag)).\n")
        }
    }

    func installAppUpdate() async {
        guard !isBusy, !isStagingUpdate else { return }
        isStagingUpdate = true
        isBusy = true
        busyLabel = "Downloading & verifying update..."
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
            lastError = msg.isEmpty ? "Failed downloading update." : msg
            appendLog("[update failed]\n")
            return
        }

        appendLog("[update] Verified SHA-256 and code signature for \(staged.check.latestTag). Relaunching...\n")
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
