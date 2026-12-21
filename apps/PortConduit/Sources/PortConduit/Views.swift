import AppKit
import SwiftUI

enum SidebarTab: String, CaseIterable, Identifiable {
    case containers = "Containers"
    case modules = "Modules & Browser"
    case printers = "Printers & PDF"
    case runtime = "Wine Runtime"

    var id: String { rawValue }
    var icon: String {
        switch self {
        case .containers: return "shippingbox"
        case .modules: return "puzzlepiece.extension"
        case .printers: return "printer"
        case .runtime: return "cpu"
        }
    }
}

struct RootView: View {
    @EnvironmentObject var state: AppState
    @State private var selectedTab: SidebarTab = .containers

    var body: some View {
        NavigationSplitView {
            List(SidebarTab.allCases, selection: $selectedTab) { tab in
                Label(tab.rawValue, systemImage: tab.icon).tag(tab)
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 185, ideal: 205)
        } detail: {
            VStack(spacing: 0) {
                if let err = state.lastError {
                    HStack {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundColor(.orange)
                        Text(err)
                            .font(.callout)
                            .lineLimit(3)
                        Spacer()
                        Button("Dismiss") { state.lastError = nil }
                    }
                    .padding(10)
                    .background(Color.orange.opacity(0.12))
                } else if let check = state.updateCheck, check.updateAvailable, !state.updateBannerDismissed {
                    HStack {
                        Image(systemName: "arrow.down.circle.fill")
                            .foregroundColor(.accentColor)
                        Text("PortConduit \(check.latestTag) is available (current: \(check.currentVersion)).")
                            .font(.callout)
                        Spacer()
                        if check.inPlaceSupported {
                            Button("Update & Relaunch…") {
                                state.confirmAppUpdate = true
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                            .disabled(state.isBusy || state.isStagingUpdate)
                        } else if let url = URL(string: check.releaseURL) {
                            Button("View Release") {
                                NSWorkspace.shared.open(url)
                            }
                            .controlSize(.small)
                        }
                        Button("Dismiss") { state.updateBannerDismissed = true }
                            .controlSize(.small)
                    }
                    .padding(10)
                    .background(Color.accentColor.opacity(0.1))
                }

                Group {
                    switch selectedTab {
                    case .containers:
                        ContainersTabView()
                    case .modules:
                        ModulesTabView()
                    case .printers:
                        PrintersTabView()
                    case .runtime:
                        RuntimeTabView()
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)

                Divider()

                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        if state.isBusy {
                            ProgressView().controlSize(.small)
                            Text(state.busyLabel).font(.caption).foregroundStyle(.secondary)
                        } else {
                            Text("Activity Log").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button("Clear") { state.logs = "" }
                            .buttonStyle(.borderless)
                            .font(.caption)
                    }
                    ScrollView {
                        Text(state.logs.isEmpty ? "Ready." : state.logs)
                            .font(.system(.caption, design: .monospaced))
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .textSelection(.enabled)
                    }
                    .frame(height: 110)
                }
                .padding(10)
                .background(Color(nsColor: .textBackgroundColor))
            }
        }
        .toolbar {
            ToolbarItem(placement: .automatic) {
                Button {
                    Task { await state.refreshAll() }
                } label: {
                    Label("Refresh", systemImage: "arrow.clockwise")
                }
                .disabled(state.isBusy)
            }
        }
        .task {
            await state.refreshAll()
            await state.checkForUpdates(silent: true)
        }
        .onReceive(NotificationCenter.default.publisher(for: .portconduitCheckForUpdates)) { _ in
            selectedTab = .runtime
            Task { await state.checkForUpdates(silent: false) }
        }
        .alert("Update PortConduit?", isPresented: $state.confirmAppUpdate) {
            Button("Cancel", role: .cancel) {}
            Button("Update & Relaunch") {
                Task { await state.installAppUpdate() }
            }
        } message: {
            if let check = state.updateCheck {
                Text("Download PortConduit \(check.latestTag), verify SHA256SUMS.txt, bundle identifier, and code signature, replace PortConduit.app in place, and relaunch. Your containers and settings stay intact.")
            } else {
                Text("Download and install the latest verified PortConduit release.")
            }
        }
    }
}

struct ContainersTabView: View {
    @EnvironmentObject var state: AppState
    @State private var newName = ""
    @State private var newPrinterMode: UIPrinterMode = .pdf
    @State private var installMode: UIInstallMode = .interactive

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Virtual Windows Containers")
                    .font(.title2.bold())
                Text("Each container has its own isolated virtual Windows C: drive (`drive_c`). Install any Windows `.exe` using the normal Windows wizard or silent mode.")
                    .foregroundStyle(.secondary)
                    .font(.callout)

                GroupBox("Install a Windows .EXE or Create Container") {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            TextField("New container name (e.g. my-app)", text: $newName)
                                .textFieldStyle(.roundedBorder)
                            Picker("Printer", selection: $newPrinterMode) {
                                ForEach(UIPrinterMode.allCases) { m in
                                    Text(m.rawValue).tag(m)
                                }
                            }
                            .frame(width: 210)
                            Button("Create Container") {
                                let trimmed = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                                guard !trimmed.isEmpty else { return }
                                let mode = newPrinterMode
                                Task {
                                    var args = ["container", "create", trimmed, "--printer", mode.cliValue]
                                    if mode == .cups, let firstCups = state.printerInfo?.cupsPrinters.first {
                                        args += ["--cups-printer", firstCups]
                                    }
                                    await state.runAction(label: "Creating container \(trimmed)...", arguments: args)
                                    newName = ""
                                }
                            }
                            .disabled(state.isBusy || newName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        }

                        HStack {
                            Picker("Installer Mode", selection: $installMode) {
                                ForEach(UIInstallMode.allCases) { mode in
                                    Text(mode.rawValue).tag(mode)
                                }
                            }
                            .pickerStyle(.segmented)
                            .frame(width: 340)

                            Spacer()

                            Button {
                                if let url = state.pickExeFile(title: "Choose Windows Installer (.exe)") {
                                    let chosenMode = installMode
                                    let targetName = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                                    Task {
                                        var args = ["install", url.path, chosenMode.cliFlag]
                                        if !targetName.isEmpty {
                                            args += ["--prefix", targetName]
                                        }
                                        await state.runAction(
                                            label: "Installing \(url.lastPathComponent)...",
                                            arguments: args
                                        )
                                    }
                                }
                            } label: {
                                Label("Install .EXE…", systemImage: "square.and.arrow.down")
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)
                        }
                    }
                    .padding(6)
                }

                if state.containers.isEmpty {
                    ContentUnavailableView(
                        "No Containers Yet",
                        systemImage: "shippingbox",
                        description: Text("Create a container above or click Install .EXE to set up your first Windows app.")
                    )
                } else {
                    ForEach(state.containers) { container in
                        GroupBox {
                            HStack(alignment: .center, spacing: 12) {
                                VStack(alignment: .leading, spacing: 4) {
                                    HStack {
                                        Text(container.name).font(.headline)
                                        Text(container.initialized ? "Ready" : "Uninitialized")
                                            .font(.caption)
                                            .padding(.horizontal, 6)
                                            .padding(.vertical, 2)
                                            .background(container.initialized ? Color.green.opacity(0.18) : Color.gray.opacity(0.2))
                                            .clipShape(Capsule())
                                    }
                                    Text(container.driveC)
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                    Text(container.printers.isEmpty
                                        ? "Printers: none"
                                        : "Printers: \(container.printers.joined(separator: ", "))")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                                Spacer()
                                Button("Open C:") {
                                    NSWorkspace.shared.open(URL(fileURLWithPath: container.driveC))
                                }
                                Button("Install .EXE…") {
                                    if let url = state.pickExeFile(title: "Install .exe into \(container.name)") {
                                        let chosenMode = installMode
                                        Task {
                                            await state.runAction(
                                                label: "Installing \(url.lastPathComponent) into \(container.name)...",
                                                arguments: ["install", url.path, "--prefix", container.name, chosenMode.cliFlag]
                                            )
                                        }
                                    }
                                }
                                .disabled(state.isBusy)
                                Button("Run .EXE…") {
                                    if let url = state.pickExeFile(title: "Run .exe in \(container.name)") {
                                        Task {
                                            await state.runAction(
                                                label: "Running \(url.lastPathComponent)...",
                                                arguments: ["run", url.path, "--prefix", container.name]
                                            )
                                        }
                                    }
                                }
                                .disabled(state.isBusy)
                            }
                            .padding(4)
                        }
                    }
                }
            }
            .padding(20)
        }
    }
}

struct ModulesTabView: View {
    private static let chromeWebStoreURL = URL(
        string: "https://chromewebstore.google.com/detail/ccocdilknjamilicicfelonicafkpjom"
    )!
    private static let officialExtensionID = "ccocdilknjamilicicfelonicafkpjom"

    @EnvironmentObject var state: AppState
    @State private var installMode: UIInstallMode = .interactive
    @State private var extensionID: String = ""
    @State private var showAdvancedBridgeOptions = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Compatibility Modules & Browser Bridge")
                    .font(.title2.bold())
                Text("PortConduit never bundles vendor installers. Download the installer directly from your portal (e.g. ~/Downloads/ICT_REPORTX_SETUP.exe), then select it below.")
                    .font(.callout)
                    .foregroundStyle(.secondary)

                HStack {
                    Text("Installer Mode:").font(.callout.weight(.medium))
                    Picker("Installer Mode", selection: $installMode) {
                        ForEach(UIInstallMode.allCases) { mode in
                            Text(mode.rawValue).tag(mode)
                        }
                    }
                    .pickerStyle(.segmented)
                    .frame(width: 340)
                }

                ForEach(state.modules) { mod in
                    GroupBox {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Text(mod.name).font(.headline)
                                Spacer()
                                Text(mod.installed ? "Installed" : "Not Installed")
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(mod.installed ? Color.green.opacity(0.18) : Color.orange.opacity(0.18))
                                    .clipShape(Capsule())
                            }
                            Text(mod.description).font(.callout).foregroundStyle(.secondary)
                            Text("Capabilities: \(mod.capabilities)  •  Expected installer: \(mod.installerFilename ?? "user EXE")")
                                .font(.caption)
                                .foregroundStyle(.secondary)

                            HStack {
                                Button {
                                    if let url = state.pickExeFile(title: "Select \(mod.installerFilename ?? "Installer .exe")") {
                                        let mode = installMode
                                        Task {
                                            await state.runAction(
                                                label: "Setting up \(mod.id)...",
                                                arguments: ["setup", mod.id, url.path, mode.cliFlag]
                                            )
                                        }
                                    }
                                } label: {
                                    Label(
                                        mod.installed ? "Reinstall from .EXE…" : "Install from Downloaded .EXE…",
                                        systemImage: "arrow.down.doc"
                                    )
                                }
                                .buttonStyle(.borderedProminent)
                                .disabled(state.isBusy)

                                Button("Open Container C:") {
                                    let driveC = URL(fileURLWithPath: mod.prefix).appendingPathComponent("drive_c")
                                    NSWorkspace.shared.open(driveC)
                                }
                                .disabled(!mod.installed)
                            }
                        }
                        .padding(4)
                    }
                }

                GroupBox("Chrome Extension & Native Messaging (Zero Background Server)") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Install PortConduit Bridge from the Chrome Web Store, then click Connect Native Messaging once. No Developer mode or Extension ID copy-paste required.")
                            .font(.callout)
                            .foregroundStyle(.secondary)

                        HStack {
                            Button {
                                NSWorkspace.shared.open(Self.chromeWebStoreURL)
                            } label: {
                                Label("Install from Chrome Web Store", systemImage: "safari")
                            }

                            Button("Connect Native Messaging") {
                                Task {
                                    await state.runAction(
                                        label: "Registering Chrome Native Messaging...",
                                        arguments: ["native-host", "install"]
                                    )
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)

                            Button("Disconnect") {
                                Task {
                                    await state.runAction(
                                        label: "Removing Native Messaging manifests...",
                                        arguments: ["native-host", "uninstall"]
                                    )
                                }
                            }
                            .disabled(state.isBusy)
                        }

                        Text("Official Extension ID: \(Self.officialExtensionID)")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)

                        DisclosureGroup("Advanced / Developer options", isExpanded: $showAdvancedBridgeOptions) {
                            VStack(alignment: .leading, spacing: 8) {
                                HStack {
                                    TextField("Custom 32-character unpacked Extension ID", text: $extensionID)
                                        .textFieldStyle(.roundedBorder)
                                    Button("Register Custom ID") {
                                        let id = extensionID.trimmingCharacters(in: .whitespacesAndNewlines)
                                        Task {
                                            await state.runAction(
                                                label: "Registering custom Chrome Extension ID...",
                                                arguments: ["native-host", "install", "--extension-id", id]
                                            )
                                        }
                                    }
                                    .disabled(state.isBusy || extensionID.trimmingCharacters(in: .whitespacesAndNewlines).count != 32)
                                }

                                HStack {
                                    Button("Reveal Extension Folder in Finder") {
                                        if let ext = ConduitCLI.resolveExtensionDir() {
                                            NSWorkspace.shared.open(ext)
                                        } else {
                                            state.lastError = "Could not locate extension/ directory."
                                        }
                                    }
                                    Button(state.isHttpBridgeRunning ? "Stop Local HTTP Fallback (65432)" : "Start Local HTTP Fallback (65432)") {
                                        state.toggleHttpBridge()
                                    }
                                }
                            }
                            .padding(.top, 6)
                        }
                        .font(.callout)
                    }
                    .padding(6)
                }
            }
            .padding(20)
        }
    }
}

struct PrintersTabView: View {
    @EnvironmentObject var state: AppState
    @State private var pdfOutDir: URL = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Desktop")
    @State private var openAfterSave = true
    @State private var tcpTarget = "127.0.0.1:9100"
    @State private var selectedCupsPrinter = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Virtual PDF, Physical CUPS & TCP Printers")
                    .font(.title2.bold())
                Text("Attach printing to any container without requiring external Windows virtual printer apps. PostScript output from Wine is converted directly to PDF via Ghostscript, sent to a macOS printer, or forwarded over TCP 9100 to another EXE.")
                    .font(.callout)
                    .foregroundStyle(.secondary)

                if let rt = state.runtime, !rt.gsInstalled {
                    GroupBox {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .foregroundColor(.orange)
                                Text("PDF Engine (Ghostscript) Not Installed")
                                    .font(.headline)
                            }
                            Text("macOS 14+ removed its built-in PostScript-to-PDF converter. Install Ghostscript (`gs`) once so PDF Auto-Save and macOS CUPS printing work.")
                                .font(.callout)
                                .foregroundStyle(.secondary)
                            HStack {
                                if rt.brewAvailable {
                                    Button("Install Ghostscript Automatically") {
                                        Task {
                                            await state.runAction(
                                                label: "Installing Ghostscript (PDF engine)...",
                                                arguments: ["runtime", "install-pdf"]
                                            )
                                        }
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .disabled(state.isBusy)
                                }
                                Button("Download macOS .pkg Installer (No Terminal)") {
                                    if let raw = rt.gsPkgURL, let url = URL(string: raw) {
                                        NSWorkspace.shared.open(url)
                                    }
                                }
                                Button("Re-check") {
                                    Task { await state.refreshAll() }
                                }
                                .disabled(state.isBusy)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(4)
                    }
                } else if let rt = state.runtime, let gsBin = rt.gsBin {
                    HStack(spacing: 6) {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundColor(.green)
                        Text("PDF Engine (Ghostscript) Ready:")
                            .font(.caption.weight(.semibold))
                        Text(gsBin)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                }

                HStack {
                    Text("Target Container:").font(.callout.weight(.medium))
                    Picker("Container", selection: $state.selectedPrinterContainer) {
                        if state.containers.isEmpty {
                            Text("digitalzone-reportx").tag("digitalzone-reportx")
                        } else {
                            ForEach(state.containers) { c in
                                Text(c.name).tag(c.name)
                            }
                        }
                    }
                    .frame(width: 240)
                    .onChange(of: state.selectedPrinterContainer) { _, _ in
                        Task { await state.refreshPrinters() }
                    }
                }

                GroupBox("Registered Wine Printers in `\(state.selectedPrinterContainer)`") {
                    VStack(alignment: .leading, spacing: 6) {
                        let list = state.printerInfo?.winePrinters ?? []
                        if list.isEmpty {
                            Text("No Wine printers registered in this container yet.")
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(list, id: \.self) { p in
                                Label(p, systemImage: "printer.fill")
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(4)
                }

                GroupBox("1. Native PDF Auto-Save Printer (Recommended)") {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text("Save folder: \(pdfOutDir.path)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                            Spacer()
                            Button("Choose Folder…") {
                                if let dir = state.pickDirectory(title: "Choose PDF Output Folder") {
                                    pdfOutDir = dir
                                }
                            }
                            Button("Open Folder") {
                                NSWorkspace.shared.open(pdfOutDir)
                            }
                        }
                        Toggle("Open PDF in Preview automatically after printing", isOn: $openAfterSave)
                        Button("Install PDF Printer (HP Color LaserJet CP2025)") {
                            let container = state.selectedPrinterContainer
                            let outPath = pdfOutDir.path
                            let openFlag = openAfterSave
                            Task {
                                var args = [
                                    "printer", "install",
                                    "--prefix", container,
                                    "--mode", "pdf",
                                    "--out-dir", outPath,
                                ]
                                if openFlag { args.append("--open") }
                                await state.runAction(label: "Installing PDF printer...", arguments: args)
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(state.isBusy)
                    }
                    .padding(6)
                }

                GroupBox("2. Physical macOS Printer (CUPS)") {
                    HStack {
                        let cups = state.printerInfo?.cupsPrinters ?? []
                        if cups.isEmpty {
                            Text("No macOS CUPS printers detected.")
                                .foregroundStyle(.secondary)
                        } else {
                            Picker("macOS Printer", selection: $selectedCupsPrinter) {
                                ForEach(cups, id: \.self) { name in
                                    Text(name).tag(name)
                                }
                            }
                            .onAppear {
                                if selectedCupsPrinter.isEmpty, let first = cups.first {
                                    selectedCupsPrinter = first
                                }
                            }
                            Button("Attach CUPS Printer") {
                                let container = state.selectedPrinterContainer
                                let target = selectedCupsPrinter.isEmpty ? (cups.first ?? "") : selectedCupsPrinter
                                guard !target.isEmpty else { return }
                                Task {
                                    await state.runAction(
                                        label: "Attaching macOS printer...",
                                        arguments: [
                                            "printer", "install",
                                            "--prefix", container,
                                            "--mode", "cups",
                                            "--cups-printer", target,
                                            "--no-default",
                                        ]
                                    )
                                }
                            }
                            .disabled(state.isBusy)
                        }
                    }
                    .padding(6)
                }

                GroupBox("3. EXE-to-EXE Raw TCP 9100 Printer (Optional)") {
                    HStack {
                        TextField("127.0.0.1:9100", text: $tcpTarget)
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 200)
                        Button("Attach TCP Printer (Samsung CLP-680 Series)") {
                            let container = state.selectedPrinterContainer
                            let target = tcpTarget.trimmingCharacters(in: .whitespacesAndNewlines)
                            Task {
                                await state.runAction(
                                    label: "Installing TCP 9100 printer...",
                                    arguments: [
                                        "printer", "install",
                                        "--prefix", container,
                                        "--mode", "tcp",
                                        "--target", target,
                                        "--no-default",
                                    ]
                                )
                            }
                        }
                        .disabled(state.isBusy)
                    }
                    .padding(6)
                }
            }
            .padding(20)
        }
    }
}

struct RuntimeTabView: View {
    @EnvironmentObject var state: AppState

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Open-Source Runtime & PDF Engine")
                    .font(.title2.bold())

                GroupBox("1. WineCX Runtime (Windows App Execution)") {
                    VStack(alignment: .leading, spacing: 8) {
                        if let rt = state.runtime {
                            HStack {
                                Image(systemName: rt.wineInstalled ? "checkmark.circle.fill" : "xmark.circle.fill")
                                    .foregroundColor(rt.wineInstalled ? .green : .red)
                                Text(rt.wineInstalled ? "WineCX Runtime Ready" : "WineCX Runtime Not Installed")
                                    .font(.headline)
                            }
                            Text("Wine binary: \(rt.wineBin ?? "(not installed)")")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text("Runtime root: \(rt.runtimeRoot)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text("State root: \(rt.stateRoot)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        } else {
                            Text("Checking runtime status...").foregroundStyle(.secondary)
                        }

                        HStack {
                            Button("Install / Verify Open-Source WineCX 26.3.0") {
                                Task {
                                    await state.runAction(
                                        label: "Installing WineCX runtime...",
                                        arguments: ["runtime", "install"]
                                    )
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)

                            Button("Open State Folder") {
                                if let root = state.runtime?.stateRoot {
                                    NSWorkspace.shared.open(URL(fileURLWithPath: root))
                                }
                            }
                        }
                        .padding(.top, 4)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }

                GroupBox("2. Ghostscript PDF Engine (PDF Auto-Save & macOS CUPS Printing)") {
                    VStack(alignment: .leading, spacing: 8) {
                        if let rt = state.runtime {
                            HStack {
                                Image(systemName: rt.gsInstalled ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                                    .foregroundColor(rt.gsInstalled ? .green : .orange)
                                Text(rt.gsInstalled ? "Ghostscript Ready" : "Ghostscript Not Installed")
                                    .font(.headline)
                            }
                            Text("Ghostscript binary: \(rt.gsBin ?? "(not installed)")")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text("Converts Wine PostScript print output to PDF (~/Desktop/PortConduit_*.pdf) and feeds macOS CUPS printers on macOS 14+.")
                                .font(.caption)
                                .foregroundStyle(.secondary)

                            HStack {
                                if !rt.gsInstalled && rt.brewAvailable {
                                    Button("Install Ghostscript Automatically") {
                                        Task {
                                            await state.runAction(
                                                label: "Installing Ghostscript (PDF engine)...",
                                                arguments: ["runtime", "install-pdf"]
                                            )
                                        }
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .disabled(state.isBusy)
                                }
                                Button("Download Official macOS .pkg (No Terminal)") {
                                    if let raw = rt.gsPkgURL, let url = URL(string: raw) {
                                        NSWorkspace.shared.open(url)
                                    }
                                }
                            }
                            .padding(.top, 4)
                        } else {
                            Text("Checking PDF engine status...").foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }
                GroupBox("3. App Updates") {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text("Installed version: \(state.appVersion)")
                                .font(.callout.weight(.medium))
                            Spacer()
                            if let check = state.updateCheck {
                                Text(check.updateAvailable ? "Update available: \(check.latestTag)" : "Up to date (\(check.latestTag))")
                                    .font(.caption.weight(.semibold))
                                    .foregroundColor(check.updateAvailable ? .accentColor : .green)
                            }
                        }
                        Text("Updates verify SHA256SUMS.txt, bundle identifier, and code signature before replacing PortConduit.app in place. Your containers and Chrome bridge stay intact.")
                            .font(.caption)
                            .foregroundStyle(.secondary)

                        HStack {
                            Button(state.isCheckingUpdate ? "Checking…" : "Check for Updates") {
                                Task { await state.checkForUpdates(silent: false) }
                            }
                            .disabled(state.isCheckingUpdate || state.isBusy)

                            if let check = state.updateCheck, check.updateAvailable {
                                if check.inPlaceSupported {
                                    Button("Update to \(check.latestTag) & Relaunch…") {
                                        state.confirmAppUpdate = true
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .disabled(state.isBusy || state.isStagingUpdate)
                                } else if let url = URL(string: check.releaseURL) {
                                    Button("Open Release Page") {
                                        NSWorkspace.shared.open(url)
                                    }
                                    .buttonStyle(.borderedProminent)
                                }
                            }
                        }
                        .padding(.top, 2)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }
            }
            .padding(20)
        }
    }
}
