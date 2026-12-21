import AppKit
import SwiftUI

enum SidebarTab: String, CaseIterable, Identifiable {
    case containers
    case modules
    case printers
    case runtime

    var id: String { rawValue }
    var icon: String {
        switch self {
        case .containers: return "shippingbox"
        case .modules: return "puzzlepiece.extension"
        case .printers: return "printer"
        case .runtime: return "cpu"
        }
    }

    func title(_ lang: AppLanguage) -> String {
        switch self {
        case .containers: return lang.pick("Containers", "컨테이너")
        case .modules: return lang.pick("Modules & Browser", "모듈 및 브라우저")
        case .printers: return lang.pick("Printers & PDF", "프린터 및 PDF")
        case .runtime: return lang.pick("Wine Runtime", "런타임 및 업데이트")
        }
    }
}

struct RootView: View {
    @EnvironmentObject var state: AppState
    @State private var selectedTab: SidebarTab = .containers

    var body: some View {
        NavigationSplitView {
            List(SidebarTab.allCases, selection: $selectedTab) { tab in
                Label(tab.title(state.language), systemImage: tab.icon).tag(tab)
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 190, ideal: 210)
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
                        Button(state.t("Dismiss", "닫기")) { state.lastError = nil }
                    }
                    .padding(10)
                    .background(Color.orange.opacity(0.12))
                } else if let check = state.updateCheck, check.updateAvailable, !state.updateBannerDismissed {
                    HStack {
                        Image(systemName: "arrow.down.circle.fill")
                            .foregroundColor(.accentColor)
                        Text(state.t(
                            "PortConduit \(check.latestTag) is available (current: \(check.currentVersion)).",
                            "PortConduit \(check.latestTag) 업데이트가 있습니다 (현재: \(check.currentVersion))."
                        ))
                        .font(.callout)
                        Spacer()
                        if check.inPlaceSupported {
                            Button(state.t("Update & Relaunch…", "업데이트 후 재실행…")) {
                                state.confirmAppUpdate = true
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                            .disabled(state.isBusy || state.isStagingUpdate)
                        } else if let url = URL(string: check.releaseURL) {
                            Button(state.t("View Release", "릴리즈 보기")) {
                                NSWorkspace.shared.open(url)
                            }
                            .controlSize(.small)
                        }
                        Button(state.t("Dismiss", "닫기")) { state.updateBannerDismissed = true }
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
                            Text(state.t("Activity Log", "작업 로그")).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button(state.t("Clear", "지우기")) { state.logs = "" }
                            .buttonStyle(.borderless)
                            .font(.caption)
                    }
                    ScrollView {
                        Text(state.logs.isEmpty ? state.t("Ready.", "준비 완료.") : state.logs)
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
                Menu {
                    Picker(state.t("Language", "언어"), selection: $state.language) {
                        ForEach(AppLanguage.allCases) { lang in
                            Text(lang.menuLabel).tag(lang)
                        }
                    }
                } label: {
                    Label(state.t("Language", "언어"), systemImage: "globe")
                }
            }
            ToolbarItem(placement: .automatic) {
                Button {
                    Task { await state.refreshAll() }
                } label: {
                    Label(state.t("Refresh", "새로고침"), systemImage: "arrow.clockwise")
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
        .alert(state.t("Update PortConduit?", "PortConduit를 업데이트할까요?"), isPresented: $state.confirmAppUpdate) {
            Button(state.t("Cancel", "취소"), role: .cancel) {}
            Button(state.t("Update & Relaunch", "업데이트 후 재실행")) {
                Task { await state.installAppUpdate() }
            }
        } message: {
            if let check = state.updateCheck {
                Text(state.t(
                    "Download PortConduit \(check.latestTag), verify SHA256SUMS.txt, bundle identifier, and code signature, replace PortConduit.app in place, and relaunch. Your containers and settings stay intact.",
                    "PortConduit \(check.latestTag)를 내려받아 SHA256SUMS.txt, 번들 ID, 코드 서명을 검증한 뒤 교체하고 재실행합니다. 기존 컨테이너와 설정은 그대로 유지됩니다."
                ))
            } else {
                Text(state.t(
                    "Download and install the latest verified PortConduit release.",
                    "검증된 최신 PortConduit 릴리즈를 내려받아 설치합니다."
                ))
            }
        }
    }
}

struct ContainersTabView: View {
    @EnvironmentObject var state: AppState
    @State private var newName = ""
    @State private var newPrinterMode: UIPrinterMode = .pdf
    @State private var installMode: UIInstallMode = .interactive
    @State private var containerToDelete: ContainerItem?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(state.t("Virtual Windows Containers", "가상 Windows 컨테이너"))
                    .font(.title2.bold())
                Text(state.t(
                    "Each container has its own isolated virtual Windows C: drive (`drive_c`). Install any Windows `.exe` using the normal Windows wizard or silent mode.",
                    "각 컨테이너는 독립된 가상 Windows C: 드라이브(drive_c)를 가집니다. 설치 마법사 창 또는 자동 설치 모드로 원하는 Windows .exe를 설치할 수 있습니다."
                ))
                .foregroundStyle(.secondary)
                .font(.callout)

                GroupBox(state.t("Install a Windows .EXE or Create Container", "Windows .EXE 설치 또는 컨테이너 생성")) {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            TextField(
                                state.t("New container name (e.g. my-app)", "새 컨테이너 이름 (예: my-app)"),
                                text: $newName
                            )
                            .textFieldStyle(.roundedBorder)
                            Picker(state.t("Printer", "프린터"), selection: $newPrinterMode) {
                                ForEach(UIPrinterMode.allCases) { m in
                                    Text(m.title(state.language)).tag(m)
                                }
                            }
                            .frame(width: 220)
                            Button(state.t("Create Container", "컨테이너 생성")) {
                                let trimmed = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                                guard !trimmed.isEmpty else { return }
                                let mode = newPrinterMode
                                Task {
                                    var args = ["container", "create", trimmed, "--printer", mode.cliValue]
                                    if mode == .cups, let firstCups = state.printerInfo?.cupsPrinters.first {
                                        args += ["--cups-printer", firstCups]
                                    }
                                    await state.runAction(
                                        label: state.t("Creating container \(trimmed)...", "컨테이너 '\(trimmed)' 생성 중..."),
                                        arguments: args
                                    )
                                    newName = ""
                                }
                            }
                            .disabled(state.isBusy || newName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        }

                        HStack {
                            Picker(state.t("Installer Mode", "설치 방식"), selection: $installMode) {
                                ForEach(UIInstallMode.allCases) { mode in
                                    Text(mode.title(state.language)).tag(mode)
                                }
                            }
                            .pickerStyle(.segmented)
                            .frame(width: 340)

                            Spacer()

                            Button {
                                if let url = state.pickExeFile(title: state.t("Choose Windows Installer (.exe)", "Windows 설치 파일(.exe) 선택")) {
                                    let chosenMode = installMode
                                    let targetName = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                                    Task {
                                        var args = ["install", url.path, chosenMode.cliFlag]
                                        if !targetName.isEmpty {
                                            args += ["--prefix", targetName]
                                        }
                                        await state.runAction(
                                            label: state.t("Installing \(url.lastPathComponent)...", "\(url.lastPathComponent) 설치 중..."),
                                            arguments: args
                                        )
                                    }
                                }
                            } label: {
                                Label(state.t("Install .EXE…", ".EXE 설치…"), systemImage: "square.and.arrow.down")
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)
                        }
                    }
                    .padding(6)
                }

                if state.containers.isEmpty {
                    ContentUnavailableView(
                        state.t("No Containers Yet", "아직 컨테이너가 없습니다"),
                        systemImage: "shippingbox",
                        description: Text(state.t(
                            "Create a container above or click Install .EXE to set up your first Windows app.",
                            "위에서 컨테이너를 만들거나 .EXE 설치 버튼을 눌러 첫 Windows 앱을 설치해 보세요."
                        ))
                    )
                } else {
                    ForEach(state.containers) { container in
                        GroupBox {
                            HStack(alignment: .center, spacing: 12) {
                                VStack(alignment: .leading, spacing: 4) {
                                    HStack {
                                        Text(container.name).font(.headline)
                                        Text(container.initialized
                                            ? state.t("Ready", "준비됨")
                                            : state.t("Uninitialized", "초기화 필요"))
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
                                        ? state.t("Printers: none", "프린터: 없음")
                                        : state.t("Printers: \(container.printers.joined(separator: ", "))", "프린터: \(container.printers.joined(separator: ", "))"))
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                                Spacer()
                                Button(state.t("Open C:", "C: 열기")) {
                                    NSWorkspace.shared.open(URL(fileURLWithPath: container.driveC))
                                }
                                Button(state.t("Install .EXE…", ".EXE 설치…")) {
                                    if let url = state.pickExeFile(title: state.t("Install .exe into \(container.name)", "\(container.name)에 설치할 .exe 선택")) {
                                        let chosenMode = installMode
                                        Task {
                                            await state.runAction(
                                                label: state.t("Installing \(url.lastPathComponent) into \(container.name)...", "\(url.lastPathComponent) → \(container.name) 설치 중..."),
                                                arguments: ["install", url.path, "--prefix", container.name, chosenMode.cliFlag]
                                            )
                                        }
                                    }
                                }
                                .disabled(state.isBusy)
                                Button(state.t("Run .EXE…", ".EXE 실행…")) {
                                    if let url = state.pickExeFile(title: state.t("Run .exe in \(container.name)", "\(container.name)에서 실행할 .exe 선택")) {
                                        Task {
                                            await state.runAction(
                                                label: state.t("Running \(url.lastPathComponent)...", "\(url.lastPathComponent) 실행 중..."),
                                                arguments: ["run", url.path, "--prefix", container.name]
                                            )
                                        }
                                    }
                                }
                                .disabled(state.isBusy)
                                Button(role: .destructive) {
                                    containerToDelete = container
                                } label: {
                                    Image(systemName: "trash")
                                }
                                .help(state.t("Delete container", "컨테이너 삭제"))
                                .disabled(state.isBusy)
                            }
                            .padding(4)
                        }
                    }
                }
            }
            .padding(20)
        }
        .alert(
            state.t("Delete Container?", "컨테이너를 삭제할까요?"),
            isPresented: Binding(
                get: { containerToDelete != nil },
                set: { if !$0 { containerToDelete = nil } }
            ),
            presenting: containerToDelete
        ) { target in
            Button(state.t("Cancel", "취소"), role: .cancel) {}
            Button(state.t("Delete", "삭제"), role: .destructive) {
                Task {
                    await state.runAction(
                        label: state.t("Deleting container \(target.name)...", "컨테이너 '\(target.name)' 삭제 중..."),
                        arguments: ["container", "delete", target.name, "--confirm"]
                    )
                }
            }
        } message: { target in
            Text(state.t(
                "This permanently deletes '\(target.name)' and its virtual Windows C: drive (\(target.driveC)).",
                "'\(target.name)' 컨테이너와 내부 가상 Windows C: 드라이브(\(target.driveC))가 영구 삭제됩니다."
            ))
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
                Text(state.t("Compatibility Modules & Browser Bridge", "호환 모듈 및 브라우저 브릿지"))
                    .font(.title2.bold())
                Text(state.t(
                    "PortConduit never bundles vendor installers. Download the installer directly from your portal (e.g. ~/Downloads/ICT_REPORTX_SETUP.exe), then select it below.",
                    "PortConduit은 외부 제조사 설치 파일을 포함하거나 자동 다운로드하지 않습니다. 포털에서 직접 내려받은 설치 파일(예: ~/Downloads/ICT_REPORTX_SETUP.exe)을 아래에서 선택해 주세요."
                ))
                .font(.callout)
                .foregroundStyle(.secondary)

                HStack {
                    Text(state.t("Installer Mode:", "설치 방식:")).font(.callout.weight(.medium))
                    Picker(state.t("Installer Mode", "설치 방식"), selection: $installMode) {
                        ForEach(UIInstallMode.allCases) { mode in
                            Text(mode.title(state.language)).tag(mode)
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
                                Text(mod.installed
                                    ? state.t("Installed", "설치됨")
                                    : state.t("Not Installed", "미설치"))
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(mod.installed ? Color.green.opacity(0.18) : Color.orange.opacity(0.18))
                                    .clipShape(Capsule())
                            }
                            Text(mod.description).font(.callout).foregroundStyle(.secondary)
                            Text(state.t(
                                "Capabilities: \(mod.capabilities)  •  Expected installer: \(mod.installerFilename ?? "user EXE")",
                                "기능: \(mod.capabilities)  •  설치 파일명: \(mod.installerFilename ?? "사용자 EXE")"
                            ))
                            .font(.caption)
                            .foregroundStyle(.secondary)

                            HStack {
                                Button {
                                    if let url = state.pickExeFile(title: state.t(
                                        "Select \(mod.installerFilename ?? "Installer .exe")",
                                        "\(mod.installerFilename ?? "설치 파일 .exe") 선택"
                                    )) {
                                        let mode = installMode
                                        Task {
                                            await state.runAction(
                                                label: state.t("Setting up \(mod.id)...", "\(mod.id) 설정 중..."),
                                                arguments: ["setup", mod.id, url.path, mode.cliFlag]
                                            )
                                        }
                                    }
                                } label: {
                                    Label(
                                        mod.installed
                                            ? state.t("Reinstall from .EXE…", ".EXE로 재설치…")
                                            : state.t("Install from Downloaded .EXE…", "내려받은 .EXE로 설치…"),
                                        systemImage: "arrow.down.doc"
                                    )
                                }
                                .buttonStyle(.borderedProminent)
                                .disabled(state.isBusy)

                                Button(state.t("Open Container C:", "컨테이너 C: 열기")) {
                                    let driveC = URL(fileURLWithPath: mod.prefix).appendingPathComponent("drive_c")
                                    NSWorkspace.shared.open(driveC)
                                }
                                .disabled(!mod.installed)
                            }
                        }
                        .padding(4)
                    }
                }

                GroupBox(state.t(
                    "Chrome Extension & Native Messaging (Zero Background Server)",
                    "Chrome 확장 및 Native Messaging (상시 서버 없음)"
                )) {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(state.t(
                            "Install PortConduit Bridge from the Chrome Web Store, then click Connect Native Messaging once. No Developer mode or Extension ID copy-paste required.",
                            "Chrome 웹 스토어에서 PortConduit Bridge를 설치한 뒤 '브라우저 연결' 버튼만 한 번 누르세요. 개발자 모드나 확장 ID 복붙이 필요 없습니다."
                        ))
                        .font(.callout)
                        .foregroundStyle(.secondary)

                        HStack {
                            Button {
                                NSWorkspace.shared.open(Self.chromeWebStoreURL)
                            } label: {
                                Label(
                                    state.t("Install from Chrome Web Store", "Chrome 웹 스토어에서 설치"),
                                    systemImage: "safari"
                                )
                            }

                            Button(state.t("Connect Native Messaging", "브라우저 연결")) {
                                Task {
                                    await state.runAction(
                                        label: state.t("Registering Chrome Native Messaging...", "Chrome Native Messaging 등록 중..."),
                                        arguments: ["native-host", "install"]
                                    )
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)

                            Button(state.t("Disconnect", "연결 해제")) {
                                Task {
                                    await state.runAction(
                                        label: state.t("Removing Native Messaging manifests...", "Native Messaging 연결 해제 중..."),
                                        arguments: ["native-host", "uninstall"]
                                    )
                                }
                            }
                            .disabled(state.isBusy)
                        }

                        Text(state.t(
                            "Official Extension ID: \(Self.officialExtensionID)",
                            "공식 확장 ID: \(Self.officialExtensionID)"
                        ))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)

                        DisclosureGroup(state.t("Advanced / Developer options", "고급 / 개발자 옵션"), isExpanded: $showAdvancedBridgeOptions) {
                            VStack(alignment: .leading, spacing: 8) {
                                HStack {
                                    TextField(
                                        state.t("Custom 32-character unpacked Extension ID", "개발용 32자리 압축해제 확장 ID"),
                                        text: $extensionID
                                    )
                                    .textFieldStyle(.roundedBorder)
                                    Button(state.t("Register Custom ID", "커스텀 ID 등록")) {
                                        let id = extensionID.trimmingCharacters(in: .whitespacesAndNewlines)
                                        Task {
                                            await state.runAction(
                                                label: state.t("Registering custom Chrome Extension ID...", "커스텀 Chrome 확장 ID 등록 중..."),
                                                arguments: ["native-host", "install", "--extension-id", id]
                                            )
                                        }
                                    }
                                    .disabled(state.isBusy || extensionID.trimmingCharacters(in: .whitespacesAndNewlines).count != 32)
                                }

                                HStack {
                                    Button(state.t("Reveal Extension Folder in Finder", "Finder에서 확장 폴더 열기")) {
                                        if let ext = ConduitCLI.resolveExtensionDir() {
                                            NSWorkspace.shared.open(ext)
                                        } else {
                                            state.lastError = state.t("Could not locate extension/ directory.", "extension/ 폴더를 찾을 수 없습니다.")
                                        }
                                    }
                                    Button(state.isHttpBridgeRunning
                                        ? state.t("Stop Local HTTP Fallback (65432)", "로컬 HTTP 보조 서버 중지 (65432)")
                                        : state.t("Start Local HTTP Fallback (65432)", "로컬 HTTP 보조 서버 시작 (65432)"))
                                    {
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
    @State private var showAdvancedPrinterOptions = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(state.t("PDF Auto-Save & Printers", "PDF 자동 저장 및 프린터"))
                    .font(.title2.bold())
                Text(state.t(
                    "Save prints directly to PDF or send them to a printer connected to your Mac — no external Windows virtual printer app needed.",
                    "별도 Windows 가상 프린터 없이 PDF로 자동 저장하거나, Mac에 연결된 실제 프린터로 바로 출력할 수 있습니다."
                ))
                .font(.callout)
                .foregroundStyle(.secondary)

                if let rt = state.runtime, !rt.gsInstalled {
                    GroupBox {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .foregroundColor(.orange)
                                Text(state.t("PDF Engine (Ghostscript) Not Installed", "PDF 엔진(Ghostscript)이 설치되지 않았습니다"))
                                    .font(.headline)
                            }
                            Text(state.t(
                                "macOS 14+ removed its built-in PDF converter. Install Ghostscript once so PDF saving and printing work.",
                                "macOS 14 이상에서는 기본 PDF 변환기가 제거되었습니다. PDF 저장과 프린터 출력을 위해 Ghostscript를 한 번 설치해 주세요."
                            ))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            HStack {
                                if rt.brewAvailable {
                                    Button(state.t("Install Ghostscript Automatically", "Ghostscript 자동 설치")) {
                                        Task {
                                            await state.runAction(
                                                label: state.t("Installing Ghostscript (PDF engine)...", "Ghostscript(PDF 엔진) 설치 중..."),
                                                arguments: ["runtime", "install-pdf"]
                                            )
                                        }
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .disabled(state.isBusy)
                                }
                                Button(state.t("Download macOS .pkg Installer (No Terminal)", "macOS .pkg 설치 파일 받기 (터미널 불필요)")) {
                                    if let raw = rt.gsPkgURL, let url = URL(string: raw) {
                                        NSWorkspace.shared.open(url)
                                    }
                                }
                                Button(state.t("Re-check", "다시 확인")) {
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
                        Text(state.t("PDF Engine (Ghostscript) Ready:", "PDF 엔진(Ghostscript) 준비됨:"))
                            .font(.caption.weight(.semibold))
                        Text(gsBin)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                }

                if state.containers.isEmpty {
                    ContentUnavailableView(
                        state.t("No Containers Yet", "아직 컨테이너가 없습니다"),
                        systemImage: "printer",
                        description: Text(state.t(
                            "Create a container or install a module first, then attach PDF Auto-Save or a printer here.",
                            "먼저 컨테이너를 만들거나 모듈을 설치한 뒤 PDF 자동 저장 또는 프린터를 연결해 주세요."
                        ))
                    )
                } else {
                    HStack {
                        Text(state.t("Target Container:", "대상 컨테이너:")).font(.callout.weight(.medium))
                        Picker(state.t("Container", "컨테이너"), selection: $state.selectedPrinterContainer) {
                            ForEach(state.containers) { c in
                                Text(c.name).tag(c.name)
                            }
                        }
                        .frame(width: 240)
                        .onChange(of: state.selectedPrinterContainer) { _, _ in
                            Task { await state.refreshPrinters() }
                        }
                    }

                    GroupBox(state.t(
                        "Registered Printers in `\(state.selectedPrinterContainer)`",
                        "'\(state.selectedPrinterContainer)'에 등록된 프린터"
                    )) {
                        VStack(alignment: .leading, spacing: 6) {
                            let list = state.printerInfo?.winePrinters ?? []
                            if list.isEmpty {
                                Text(state.t(
                                    "No printers registered in this container yet.",
                                    "이 컨테이너에 등록된 프린터가 없습니다."
                                ))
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
                }

                GroupBox(state.t("1. PDF Auto-Save (Recommended)", "1. PDF 자동 저장 (권장)")) {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text(state.t("Save folder: \(pdfOutDir.path)", "저장 폴더: \(pdfOutDir.path)"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                            Spacer()
                            Button(state.t("Choose Folder…", "폴더 선택…")) {
                                if let dir = state.pickDirectory(title: state.t("Choose PDF Output Folder", "PDF 저장 폴더 선택")) {
                                    pdfOutDir = dir
                                }
                            }
                            Button(state.t("Open Folder", "폴더 열기")) {
                                NSWorkspace.shared.open(pdfOutDir)
                            }
                        }
                        Toggle(
                            state.t(
                                "Open PDF in Preview automatically after printing",
                                "출력 후 미리보기(Preview)로 PDF 자동 열기"
                            ),
                            isOn: $openAfterSave
                        )
                        Button(state.t(
                            "Enable PDF Auto-Save",
                            "PDF 자동 저장 등록"
                        )) {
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
                                await state.runAction(
                                    label: state.t("Installing PDF printer...", "PDF 자동 저장 등록 중..."),
                                    arguments: args
                                )
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(state.isBusy || state.containers.isEmpty)
                    }
                    .padding(6)
                }

                GroupBox(state.t("2. Printer", "2. 프린터")) {
                    HStack {
                        let cups = state.printerInfo?.resolvedCupsPrinters ?? []
                        if cups.isEmpty {
                            Text(state.t("No printers connected to this Mac.", "이 Mac에 연결된 프린터가 없습니다."))
                                .foregroundStyle(.secondary)
                        } else {
                            Picker(state.t("Printer", "프린터"), selection: $selectedCupsPrinter) {
                                ForEach(cups) { printer in
                                    Text(printer.displayName).tag(printer.name)
                                }
                            }
                            .onAppear {
                                if selectedCupsPrinter.isEmpty, let first = cups.first {
                                    selectedCupsPrinter = first.name
                                }
                            }
                            Button(state.t("Connect Printer", "프린터 연결")) {
                                let container = state.selectedPrinterContainer
                                let target = selectedCupsPrinter.isEmpty ? (cups.first?.name ?? "") : selectedCupsPrinter
                                guard !target.isEmpty else { return }
                                Task {
                                    await state.runAction(
                                        label: state.t("Connecting printer...", "프린터 연결 중..."),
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
                            .disabled(state.isBusy || state.containers.isEmpty)
                        }
                    }
                    .padding(6)
                }

                DisclosureGroup(
                    state.t("Advanced: EXE-to-EXE TCP 9100 Bridge", "고급: EXE 간 TCP 9100 연동"),
                    isExpanded: $showAdvancedPrinterOptions
                ) {
                    HStack {
                        TextField("127.0.0.1:9100", text: $tcpTarget)
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 200)
                        Button(state.t(
                            "Attach TCP Printer (Samsung CLP-680 Series)",
                            "TCP 프린터 연결 (Samsung CLP-680 Series)"
                        )) {
                            let container = state.selectedPrinterContainer
                            let target = tcpTarget.trimmingCharacters(in: .whitespacesAndNewlines)
                            Task {
                                await state.runAction(
                                    label: state.t("Installing TCP 9100 printer...", "TCP 9100 프린터 등록 중..."),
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
                        .disabled(state.isBusy || state.containers.isEmpty)
                    }
                    .padding(.top, 6)
                }
                .font(.callout)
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
                Text(state.t("Open-Source Runtime & PDF Engine", "런타임 · PDF 엔진 · 업데이트"))
                    .font(.title2.bold())

                GroupBox(state.t("1. WineCX Runtime (Windows App Execution)", "1. WineCX 런타임 (Windows 앱 실행 엔진)")) {
                    VStack(alignment: .leading, spacing: 8) {
                        if let rt = state.runtime {
                            HStack {
                                Image(systemName: rt.wineInstalled ? "checkmark.circle.fill" : "xmark.circle.fill")
                                    .foregroundColor(rt.wineInstalled ? .green : .red)
                                Text(rt.wineInstalled
                                    ? state.t("WineCX Runtime Ready", "WineCX 런타임 준비됨")
                                    : state.t("WineCX Runtime Not Installed", "WineCX 런타임 미설치"))
                                    .font(.headline)
                            }
                            Text(state.t(
                                "Wine binary: \(rt.wineBin ?? "(not installed)")",
                                "Wine 경로: \(rt.wineBin ?? "(미설치)")"
                            ))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            Text(state.t("Runtime root: \(rt.runtimeRoot)", "런타임 폴더: \(rt.runtimeRoot)"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text(state.t("State root: \(rt.stateRoot)", "데이터 폴더: \(rt.stateRoot)"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        } else {
                            Text(state.t("Checking runtime status...", "런타임 상태 확인 중...")).foregroundStyle(.secondary)
                        }

                        HStack {
                            Button(state.t(
                                "Install / Verify Open-Source WineCX 26.3.0",
                                "오픈소스 WineCX 26.3.0 설치 / 확인"
                            )) {
                                Task {
                                    await state.runAction(
                                        label: state.t("Installing WineCX runtime...", "WineCX 런타임 설치 중..."),
                                        arguments: ["runtime", "install"]
                                    )
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)

                            Button(state.t("Open State Folder", "데이터 폴더 열기")) {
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

                GroupBox(state.t(
                    "2. Ghostscript PDF Engine (PDF Auto-Save & Printing)",
                    "2. Ghostscript PDF 엔진 (PDF 자동 저장 · 프린터 출력)"
                )) {
                    VStack(alignment: .leading, spacing: 8) {
                        if let rt = state.runtime {
                            HStack {
                                Image(systemName: rt.gsInstalled ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                                    .foregroundColor(rt.gsInstalled ? .green : .orange)
                                Text(rt.gsInstalled
                                    ? state.t("Ghostscript Ready", "Ghostscript 준비됨")
                                    : state.t("Ghostscript Not Installed", "Ghostscript 미설치"))
                                    .font(.headline)
                            }
                            Text(state.t(
                                "Ghostscript binary: \(rt.gsBin ?? "(not installed)")",
                                "Ghostscript 경로: \(rt.gsBin ?? "(미설치)")"
                            ))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            Text(state.t(
                                "Converts print output to PDF (~/Desktop/PortConduit_*.pdf) and enables printing on macOS 14+.",
                                "인쇄 결과를 PDF(~/Desktop/PortConduit_*.pdf)로 변환하고, macOS 14 이상에서 실제 프린터 출력을 지원합니다."
                            ))
                            .font(.caption)
                            .foregroundStyle(.secondary)

                            HStack {
                                if !rt.gsInstalled && rt.brewAvailable {
                                    Button(state.t("Install Ghostscript Automatically", "Ghostscript 자동 설치")) {
                                        Task {
                                            await state.runAction(
                                                label: state.t("Installing Ghostscript (PDF engine)...", "Ghostscript(PDF 엔진) 설치 중..."),
                                                arguments: ["runtime", "install-pdf"]
                                            )
                                        }
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .disabled(state.isBusy)
                                }
                                Button(state.t("Download Official macOS .pkg (No Terminal)", "공식 macOS .pkg 받기 (터미널 불필요)")) {
                                    if let raw = rt.gsPkgURL, let url = URL(string: raw) {
                                        NSWorkspace.shared.open(url)
                                    }
                                }
                            }
                            .padding(.top, 4)
                        } else {
                            Text(state.t("Checking PDF engine status...", "PDF 엔진 상태 확인 중...")).foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }

                GroupBox(state.t("3. App Updates", "3. 앱 업데이트")) {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text(state.t("Installed version: \(state.appVersion)", "설치된 버전: \(state.appVersion)"))
                                .font(.callout.weight(.medium))
                            Spacer()
                            if let check = state.updateCheck {
                                Text(check.updateAvailable
                                    ? state.t("Update available: \(check.latestTag)", "업데이트 가능: \(check.latestTag)")
                                    : state.t("Up to date (\(check.latestTag))", "최신 버전 (\(check.latestTag))"))
                                    .font(.caption.weight(.semibold))
                                    .foregroundColor(check.updateAvailable ? .accentColor : .green)
                            }
                        }
                        Text(state.t(
                            "Updates verify SHA256SUMS.txt, bundle identifier, and code signature before replacing PortConduit.app in place. Your containers and Chrome bridge stay intact.",
                            "업데이트 전 SHA256SUMS.txt, 번들 ID, 코드 서명을 검증한 뒤 앱을 교체합니다. 기존 컨테이너와 Chrome 브릿지 설정은 유지됩니다."
                        ))
                        .font(.caption)
                        .foregroundStyle(.secondary)

                        HStack {
                            Button(state.isCheckingUpdate
                                ? state.t("Checking…", "확인 중…")
                                : state.t("Check for Updates", "업데이트 확인"))
                            {
                                Task { await state.checkForUpdates(silent: false) }
                            }
                            .disabled(state.isCheckingUpdate || state.isBusy)

                            if let check = state.updateCheck, check.updateAvailable {
                                if check.inPlaceSupported {
                                    Button(state.t(
                                        "Update to \(check.latestTag) & Relaunch…",
                                        "\(check.latestTag)로 업데이트 후 재실행…"
                                    )) {
                                        state.confirmAppUpdate = true
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .disabled(state.isBusy || state.isStagingUpdate)
                                } else if let url = URL(string: check.releaseURL) {
                                    Button(state.t("Open Release Page", "릴리즈 페이지 열기")) {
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
