import AppKit
import SwiftUI
import UniformTypeIdentifiers

enum SidebarTab: String, CaseIterable, Identifiable {
    case home
    case printing
    case updates
    case advanced

    var id: String { rawValue }
    var icon: String {
        switch self {
        case .home: return "house"
        case .printing: return "printer"
        case .updates: return "arrow.down.circle"
        case .advanced: return "slider.horizontal.3"
        }
    }

    func title(_ lang: AppLanguage) -> String {
        switch self {
        case .home: return lang.pick("Home", "홈")
        case .printing: return lang.pick("Printing & PDF", "인쇄 및 PDF")
        case .updates: return lang.pick("Updates", "업데이트")
        case .advanced: return lang.pick("Advanced", "고급")
        }
    }
}

struct RootView: View {
    @EnvironmentObject var state: AppState
    @State private var selectedTab: SidebarTab = .home

    var body: some View {
        NavigationSplitView {
            List(SidebarTab.allCases, selection: $selectedTab) { tab in
                HStack {
                    Label(tab.title(state.language), systemImage: tab.icon)
                    if tab == .updates && state.updateCheck?.updateAvailable == true {
                        Spacer()
                        Circle()
                            .fill(Color.accentColor)
                            .frame(width: 8, height: 8)
                    }
                }
                .tag(tab)
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 170, ideal: 185)
        } detail: {
            VStack(spacing: 0) {
                if state.isBusy {
                    HStack(spacing: 10) {
                        ProgressView().controlSize(.small)
                        Text(state.busyLabel.isEmpty
                            ? state.t("Working...", "작업 진행 중...")
                            : state.busyLabel)
                            .font(.callout.weight(.medium))
                        Spacer()
                        Button(state.showActivityLog
                            ? state.t("Hide Log", "로그 숨기기")
                            : state.t("Show Log", "로그 보기"))
                        {
                            state.showActivityLog.toggle()
                        }
                        .controlSize(.small)
                    }
                    .padding(10)
                    .background(Color.accentColor.opacity(0.10))
                } else if let err = state.lastError {
                    HStack {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundColor(.orange)
                        Text(err)
                            .font(.callout)
                            .lineLimit(4)
                            .textSelection(.enabled)
                        Spacer()
                        Button(state.t("Dismiss", "닫기")) { state.lastError = nil }
                    }
                    .padding(10)
                    .background(Color.orange.opacity(0.12))
                } else if let notice = state.statusNotice {
                    HStack {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundColor(.green)
                        Text(notice)
                            .font(.callout)
                        Spacer()
                        Button(state.t("Dismiss", "닫기")) { state.statusNotice = nil }
                            .controlSize(.small)
                    }
                    .padding(10)
                    .background(Color.green.opacity(0.12))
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
                    case .home:
                        HomeTabView()
                    case .printing:
                        PrintingTabView()
                    case .updates:
                        UpdatesTabView()
                    case .advanced:
                        AdvancedTabView()
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)

                Divider()

                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        if state.isBusy {
                            ProgressView().controlSize(.small)
                            Text(state.busyLabel)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        } else {
                            Image(systemName: state.isEnvironmentReady ? "checkmark.circle.fill" : "circle.dashed")
                                .foregroundColor(state.isEnvironmentReady ? .green : .secondary)
                                .font(.caption)
                            Text(state.isEnvironmentReady
                                ? state.t("Ready", "준비 완료")
                                : state.t("Setup needed", "초기 설정 필요"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        if state.showActivityLog {
                            Button(state.t("Clear", "지우기")) { state.logs = "" }
                                .buttonStyle(.borderless)
                                .font(.caption)
                        }
                        Button(state.showActivityLog
                            ? state.t("Hide Log", "로그 숨기기")
                            : state.t("Show Log", "로그 보기"))
                        {
                            state.showActivityLog.toggle()
                        }
                        .buttonStyle(.borderless)
                        .font(.caption)
                    }

                    if state.showActivityLog {
                        ScrollView {
                            Text(state.logs.isEmpty ? state.t("No activity yet.", "아직 로그가 없습니다.") : state.logs)
                                .font(.system(.caption, design: .monospaced))
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .textSelection(.enabled)
                        }
                        .frame(height: 115)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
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
                    Task { await state.refreshAll(clearError: true) }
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
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            if !state.isBusy {
                Task { await state.refreshAll() }
            } else {
                state.scanDownloadsForModules()
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .portconduitCheckForUpdates)) { _ in
            selectedTab = .updates
            Task { await state.checkForUpdates(silent: false) }
        }
        .sheet(item: $state.pendingDrop) { drop in
            ExeDropSheet(drop: drop)
                .environmentObject(state)
        }
        .alert(state.t("Update PortConduit?", "PortConduit를 업데이트할까요?"), isPresented: $state.confirmAppUpdate) {
            Button(state.t("Cancel", "취소"), role: .cancel) {}
            Button(state.t("Update & Relaunch", "업데이트 후 재실행")) {
                Task { await state.installAppUpdate() }
            }
        } message: {
            if let check = state.updateCheck {
                Text(state.t(
                    "Download PortConduit \(check.latestTag), verify SHA256SUMS.txt, bundle identifier, and code signature, replace PortConduit.app in place, and relaunch. Your apps and settings stay intact.",
                    "PortConduit \(check.latestTag)를 내려받아 SHA256SUMS.txt, 번들 ID, 코드 서명을 검증한 뒤 교체하고 재실행합니다. 설치된 앱과 설정은 그대로 유지됩니다."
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

// MARK: - Home Tab (Guided Setup + Drop Zone + Installed Apps)

struct HomeTabView: View {
    @EnvironmentObject var state: AppState
    @State private var isDropTargeted = false
    @State private var containerToDelete: ContainerItem?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                // 1. Guided Setup Card (collapses once everything is ready)
                setupCard

                // 2. Smart ~/Downloads Detection Banner (generic across all module.toml entries)
                ForEach(state.detectedDownloads) { item in
                    GroupBox {
                        HStack(spacing: 12) {
                            Image(systemName: "sparkles")
                                .font(.title2)
                                .foregroundColor(.accentColor)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(state.t(
                                    "Found \(item.fileURL.lastPathComponent) in Downloads",
                                    "다운로드 폴더에서 \(item.fileURL.lastPathComponent)를 찾았습니다"
                                ))
                                .font(.headline)
                                Text(state.t(
                                    "Recognized as \(item.module.name). Set up viewer, PDF Auto-Save, and Chrome bridge in one click.",
                                    "\(item.module.name) 설치 파일입니다. 열람, PDF 자동 저장, Chrome 연결까지 한 번에 설정할 수 있습니다."
                                ))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button(state.t("Install Automatically", "한 번에 설치하기")) {
                                Task {
                                    await state.setupModuleOneClick(
                                        module: item.module,
                                        exeURL: item.fileURL,
                                        interactive: false
                                    )
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)

                            Button(state.t("Wizard", "설치 창")) {
                                Task {
                                    await state.setupModuleOneClick(
                                        module: item.module,
                                        exeURL: item.fileURL,
                                        interactive: true
                                    )
                                }
                            }
                            .disabled(state.isBusy)
                        }
                        .padding(6)
                    }
                }

                // 3. Hero Drag & Drop Zone for ANY Windows .exe
                dropZone

                // 4. Installed Apps & Ready Viewers
                installedAppsSection
            }
            .padding(22)
        }
        .alert(
            state.t("Remove App Environment?", "앱 환경을 삭제할까요?"),
            isPresented: Binding(
                get: { containerToDelete != nil },
                set: { if !$0 { containerToDelete = nil } }
            ),
            presenting: containerToDelete
        ) { target in
            Button(state.t("Cancel", "취소"), role: .cancel) {}
            Button(state.t("Remove", "삭제"), role: .destructive) {
                Task {
                    await state.runAction(
                        label: state.t("Removing \(target.name)...", "'\(target.name)' 삭제 중..."),
                        arguments: ["container", "delete", target.name, "--confirm"]
                    )
                }
            }
        } message: { target in
            Text(state.t(
                "This permanently deletes '\(target.name)' and its installed Windows files.",
                "'\(target.name)' 환경과 내부에 설치된 Windows 파일이 삭제됩니다."
            ))
        }
    }

    @ViewBuilder
    private var setupCard: some View {
        if let rt = state.runtime {
            if state.isEnvironmentReady {
                HStack(spacing: 10) {
                    Image(systemName: "checkmark.seal.fill")
                        .foregroundColor(.green)
                    Text(state.t(
                        "Environment ready — drop any .exe below or open a supported website in Chrome.",
                        "환경 준비 완료 — 아래에 .exe 파일을 끌어다 놓거나 Chrome에서 지원 웹사이트를 열어보세요."
                    ))
                    .font(.callout)
                    Spacer()
                    Button(state.t("Chrome Extension", "Chrome 확장")) {
                        NSWorkspace.shared.open(AppState.chromeWebStoreURL)
                    }
                    .controlSize(.small)
                }
                .padding(12)
                .background(Color.green.opacity(0.09))
                .clipShape(RoundedRectangle(cornerRadius: 10))
            } else {
                GroupBox {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            Text(state.t("Quick Setup (One-Time)", "처음 설정 (1회만 진행)"))
                                .font(.headline)
                            Spacer()
                            Text(state.t("Takes about 1 minute", "약 1분 소요"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }

                        VStack(alignment: .leading, spacing: 6) {
                            setupRow(
                                done: rt.wineInstalled,
                                title: state.t("Windows execution engine (WineCX)", "Windows 실행 엔진 (WineCX)")
                            )
                            setupRow(
                                done: rt.gsInstalled,
                                title: state.t("PDF conversion engine (Ghostscript)", "PDF 저장 엔진 (Ghostscript)")
                            )
                            setupRow(
                                done: rt.isNativeHostInstalled,
                                title: state.t("macOS Chrome bridge registration", "macOS ↔ Chrome 브릿지 등록")
                            )
                            setupRow(
                                done: rt.isExtensionConnected,
                                title: state.t(
                                    "PortConduit Bridge Chrome extension installed & connected",
                                    "Chrome 확장 프로그램 설치 및 연결 확인 (PortConduit Bridge)"
                                )
                            )
                        }

                        if state.isLocalSetupReady && !rt.isExtensionConnected {
                            Text(state.t(
                                "Local engines are ready! Click Install Chrome Extension, add it in Chrome, then click the extension icon once to verify connection.",
                                "로컬 엔진 준비가 끝났습니다! 아래 'Chrome 확장 설치'를 눌러 추가한 뒤, 확장 아이콘을 한 번 누르면 연결이 자동 확인됩니다."
                            ))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        }

                        HStack(spacing: 10) {
                            if !state.isLocalSetupReady {
                                Button {
                                    Task { await state.prepareEnvironmentOneClick() }
                                } label: {
                                    Label(
                                        state.t("Set Up Automatically", "한 번에 준비하기"),
                                        systemImage: "wand.and.stars"
                                    )
                                }
                                .buttonStyle(.borderedProminent)
                                .disabled(state.isBusy)
                            }

                            if state.isLocalSetupReady && !rt.isExtensionConnected {
                                Button {
                                    NSWorkspace.shared.open(AppState.chromeWebStoreURL)
                                } label: {
                                    Label(
                                        state.t("Install Chrome Extension", "Chrome 확장 설치"),
                                        systemImage: "safari"
                                    )
                                }
                                .buttonStyle(.borderedProminent)
                            } else {
                                Button {
                                    NSWorkspace.shared.open(AppState.chromeWebStoreURL)
                                } label: {
                                    Label(
                                        state.t("Install Chrome Extension", "Chrome 확장 설치"),
                                        systemImage: "safari"
                                    )
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }
            }
        }
    }

    private func setupRow(done: Bool, title: String) -> some View {
        HStack(spacing: 8) {
            Image(systemName: done ? "checkmark.circle.fill" : "circle")
                .foregroundColor(done ? .green : .secondary)
            Text(title)
                .font(.callout)
                .foregroundColor(done ? .secondary : .primary)
        }
    }

    private var dropZone: some View {
        VStack(spacing: 12) {
            Image(systemName: isDropTargeted ? "arrow.down.circle.fill" : "square.and.arrow.down.on.square")
                .font(.system(size: 38))
                .foregroundColor(isDropTargeted ? .accentColor : .secondary)

            Text(state.t(
                "Drop a Windows .exe file here",
                "Windows .exe 파일을 여기에 끌어다 놓으세요"
            ))
            .font(.title3.weight(.semibold))

            Text(state.t(
                "Recognizes supported web viewers automatically (such as ICT_REPORTX_SETUP.exe) and runs any other Windows installer or app with PDF Auto-Save.",
                "지원하는 웹 증명서 뷰어(ICT_REPORTX_SETUP.exe 등)는 자동으로 알아보고, 일반 Windows 설치·실행 파일도 PDF 자동 저장과 함께 바로 실행합니다."
            ))
            .font(.callout)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.center)
            .frame(maxWidth: 520)

            Button {
                if let url = state.pickExeFile(title: state.t("Choose Windows .exe file", "Windows .exe 파일 선택")) {
                    state.handleExeSelection(url)
                }
            } label: {
                Label(state.t("Choose .EXE File…", ".EXE 파일 선택…"), systemImage: "folder")
            }
            .buttonStyle(.borderedProminent)
            .disabled(state.isBusy)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 30)
        .padding(.horizontal, 20)
        .background(
            RoundedRectangle(cornerRadius: 14)
                .fill(isDropTargeted ? Color.accentColor.opacity(0.10) : Color(nsColor: .controlBackgroundColor))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14)
                .strokeBorder(
                    isDropTargeted ? Color.accentColor : Color.secondary.opacity(0.3),
                    style: StrokeStyle(lineWidth: isDropTargeted ? 2.5 : 1.5, dash: [7, 5])
                )
        )
        .onDrop(of: [.fileURL], isTargeted: $isDropTargeted) { providers in
            guard !state.isBusy, let provider = providers.first else { return false }
            provider.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
                let rawURL: URL?
                if let data = item as? Data {
                    rawURL = URL(dataRepresentation: data, relativeTo: nil)
                } else if let url = item as? URL {
                    rawURL = url
                } else {
                    rawURL = nil
                }
                guard let url = rawURL else { return }
                let resolved = ((url as NSURL).filePathURL ?? url).standardizedFileURL
                Task { @MainActor in
                    state.handleExeSelection(resolved)
                }
            }
            return true
        }
    }

    private var installedAppsSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(state.t("My Apps", "설치된 앱"))
                .font(.headline)

            let installedModules = state.modules.filter(\.installed)
            let moduleIds = Set(state.modules.map(\.id))
            let generalContainers = state.containers.filter { !moduleIds.contains($0.name) }

            if installedModules.isEmpty && generalContainers.isEmpty {
                GroupBox {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(state.t("No apps installed yet", "아직 설치된 앱이 없습니다"))
                            .font(.callout.weight(.medium))
                        Text(state.t(
                            "Drop any Windows .exe above to install it. For web certificate portals (e.g. DigitalZone ICT_REPORTX), open your portal in Chrome to download its installer, then return here.",
                            "위 영역에 아무 Windows .exe 파일을 끌어다 놓으면 바로 설치됩니다. 대학·기관 증명서 포털(예: DigitalZone ICT_REPORTX)은 Chrome에서 설치 파일을 내려받은 뒤 이 창으로 돌아오시면 자동으로 인식됩니다."
                        ))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }
            } else {
                ForEach(installedModules) { mod in
                    GroupBox {
                        HStack(spacing: 12) {
                            Image(systemName: "doc.text.fill")
                                .font(.title2)
                                .foregroundColor(.accentColor)
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 8) {
                                    Text(mod.name).font(.headline)
                                    Text(state.t("Ready", "준비됨"))
                                        .font(.caption.weight(.semibold))
                                        .padding(.horizontal, 7)
                                        .padding(.vertical, 2)
                                        .background(Color.green.opacity(0.18))
                                        .clipShape(Capsule())
                                }
                                Text(state.t(
                                    "Open your portal in Chrome — prints automatically save to Desktop as PDF.",
                                    "Chrome에서 증명서 페이지를 열면 자동 실행되며, 출력 시 바탕화면에 PDF로 저장됩니다."
                                ))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button(state.t("PDF Folder", "PDF 폴더")) {
                                let desktop = FileManager.default.homeDirectoryForCurrentUser
                                    .appendingPathComponent("Desktop")
                                NSWorkspace.shared.open(desktop)
                            }
                            Button(state.t("Reinstall…", "재설치…")) {
                                if let url = state.pickExeFile(title: state.t(
                                    "Select \(mod.installerFilename ?? "Installer .exe")",
                                    "\(mod.installerFilename ?? "설치 파일 .exe") 선택"
                                )) {
                                    state.handleExeSelection(url)
                                }
                            }
                            .disabled(state.isBusy)
                            if let matchingContainer = state.containers.first(where: { $0.name == mod.id }) {
                                Button(role: .destructive) {
                                    containerToDelete = matchingContainer
                                } label: {
                                    Image(systemName: "trash")
                                }
                                .help(state.t("Remove", "삭제"))
                                .disabled(state.isBusy)
                            }
                        }
                        .padding(4)
                    }
                }

                ForEach(generalContainers) { container in
                    GroupBox {
                        HStack(spacing: 12) {
                            Image(systemName: "macwindow")
                                .font(.title2)
                                .foregroundColor(.secondary)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(container.name == "default"
                                    ? state.t("Default Windows Apps", "기본 Windows 앱 환경")
                                    : container.name)
                                    .font(.headline)
                                Text(container.printers.isEmpty
                                    ? state.t("Printing: off", "인쇄: 꺼짐")
                                    : state.t("Printing: \(container.printers.joined(separator: ", "))", "인쇄: \(container.printers.joined(separator: ", "))"))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button(state.t("Run .EXE…", ".EXE 실행…")) {
                                if let url = state.pickExeFile(title: state.t("Choose .exe to run", "실행할 .exe 선택")) {
                                    Task {
                                        await state.handleGenericExe(
                                            exeURL: url,
                                            runDirectly: true,
                                            enablePDF: false,
                                            interactive: true,
                                            containerName: container.name
                                        )
                                    }
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)

                            Button(state.t("Open Folder", "폴더 열기")) {
                                NSWorkspace.shared.open(URL(fileURLWithPath: container.driveC))
                            }
                            Button(role: .destructive) {
                                containerToDelete = container
                            } label: {
                                Image(systemName: "trash")
                            }
                            .help(state.t("Remove", "삭제"))
                            .disabled(state.isBusy)
                        }
                        .padding(4)
                    }
                }
            }
        }
    }
}

// MARK: - Drop / Pick Confirmation Sheet

struct ExeDropSheet: View {
    @EnvironmentObject var state: AppState
    @Environment(\.dismiss) private var dismiss

    let drop: PendingExeDrop
    @State private var runDirectly = false
    @State private var enablePDF = true
    @State private var useWizardForModule = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if let mod = drop.matchedModule {
                HStack(spacing: 10) {
                    Image(systemName: "checkmark.seal.fill")
                        .font(.title2)
                        .foregroundColor(.accentColor)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(state.t("\(mod.name) Detected", "\(mod.name) 감지됨"))
                            .font(.title3.bold())
                        Text(drop.fileURL.lastPathComponent)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }

                Text(state.t(
                    "PortConduit will automatically install the app, apply required compatibility fixes, enable PDF Auto-Save, and connect Chrome.",
                    "필요한 구성요소 설치, 호환 패치, PDF 자동 저장, Chrome 브라우저 연결까지 한 번에 자동으로 설정합니다."
                ))
                .font(.callout)
                .foregroundStyle(.secondary)

                Toggle(
                    state.t("Show Windows installer wizard instead of automatic install", "자동 설치 대신 Windows 설치 마법사 창 보면서 설치"),
                    isOn: $useWizardForModule
                )
                .font(.callout)

                HStack {
                    Spacer()
                    Button(state.t("Cancel", "취소")) { dismiss() }
                    Button(state.t("Set Up Now", "지금 설치하기")) {
                        let interactive = useWizardForModule
                        let url = drop.fileURL
                        dismiss()
                        Task {
                            await state.setupModuleOneClick(
                                module: mod,
                                exeURL: url,
                                interactive: interactive
                            )
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                }
            } else {
                HStack(spacing: 10) {
                    Image(systemName: "app.badge.checkmark")
                        .font(.title2)
                        .foregroundColor(.accentColor)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(drop.fileURL.lastPathComponent)
                            .font(.title3.bold())
                        Text(state.t("Windows application", "일반 Windows 프로그램"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }

                Picker(state.t("Action", "실행 방식"), selection: $runDirectly) {
                    Text(state.t("Install (Windows Setup Wizard)", "설치하기 (설치 마법사)")).tag(false)
                    Text(state.t("Run directly (Portable .exe)", "바로 실행 (포터블 .exe)")).tag(true)
                }
                .pickerStyle(.radioGroup)

                Toggle(
                    state.t("Enable PDF Auto-Save (~/Desktop)", "PDF 자동 저장 함께 켜기 (바탕화면 저장)"),
                    isOn: $enablePDF
                )

                Text(state.t(
                    "Installs into the default Windows environment. To use a separate isolated container, use the Advanced tab.",
                    "기본 Windows 환경에 설치됩니다. 별도로 분리된 컨테이너가 필요하면 왼쪽 '고급' 탭을 이용해 주세요."
                ))
                .font(.caption)
                .foregroundStyle(.secondary)

                HStack {
                    Spacer()
                    Button(state.t("Cancel", "취소")) { dismiss() }
                    Button(runDirectly
                        ? state.t("Run Now", "실행하기")
                        : state.t("Install", "설치하기"))
                    {
                        let direct = runDirectly
                        let pdf = enablePDF
                        let url = drop.fileURL
                        dismiss()
                        Task {
                            await state.handleGenericExe(
                                exeURL: url,
                                runDirectly: direct,
                                enablePDF: pdf,
                                interactive: true,
                                containerName: "default"
                            )
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                }
            }
        }
        .padding(22)
        .frame(width: 470)
    }
}

// MARK: - Printing & PDF Tab (Clean, No Jargon)

struct PrintingTabView: View {
    @EnvironmentObject var state: AppState
    @State private var pdfOutDir: URL = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Desktop")
    @State private var openAfterSave = true
    @State private var selectedCupsPrinter = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(state.t("PDF Auto-Save & Printers", "PDF 자동 저장 및 프린터"))
                    .font(.title2.bold())
                Text(state.t(
                    "Save prints directly to PDF or send them to a printer connected to your Mac.",
                    "인쇄 결과를 PDF로 자동 저장하거나, Mac에 연결된 실제 프린터로 바로 출력할 수 있습니다."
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
                                Button(state.t("Install Ghostscript Automatically", "Ghostscript 자동 설치")) {
                                    Task {
                                        await state.runAction(
                                            label: state.t("Installing Ghostscript...", "Ghostscript 설치 중..."),
                                            arguments: ["runtime", "install-pdf"]
                                        )
                                    }
                                }
                                .buttonStyle(.borderedProminent)
                                .disabled(state.isBusy)
                                Button(state.t("Re-check", "다시 확인")) {
                                    Task { await state.refreshAll() }
                                }
                                .disabled(state.isBusy)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(4)
                    }
                }

                if state.containers.isEmpty {
                    ContentUnavailableView(
                        state.t("No Apps Installed Yet", "아직 설치된 앱이 없습니다"),
                        systemImage: "printer",
                        description: Text(state.t(
                            "Install an app from Home first. PDF Auto-Save is enabled automatically during setup.",
                            "홈에서 앱을 먼저 설치해 주세요. 설치할 때 PDF 자동 저장이 자동으로 켜집니다."
                        ))
                    )
                } else {
                    if state.containers.count > 1 {
                        HStack {
                            Text(state.t("Target App Environment:", "대상 앱 환경:")).font(.callout.weight(.medium))
                            Picker(state.t("Environment", "환경"), selection: $state.selectedPrinterContainer) {
                                ForEach(state.containers) { c in
                                    Text(c.name == "default"
                                        ? state.t("Default Windows Apps", "기본 Windows 앱 환경")
                                        : c.name)
                                        .tag(c.name)
                                }
                            }
                            .frame(width: 240)
                            .onChange(of: state.selectedPrinterContainer) { _, _ in
                                Task { await state.refreshPrinters() }
                            }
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
                            Button(state.t("Apply PDF Auto-Save", "PDF 자동 저장 적용")) {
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
                                        label: state.t("Configuring PDF Auto-Save...", "PDF 자동 저장 설정 중..."),
                                        arguments: args
                                    )
                                }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(state.isBusy)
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
                                .disabled(state.isBusy)
                            }
                        }
                        .padding(6)
                    }
                }
            }
            .padding(22)
        }
    }
}

// MARK: - Updates Tab

struct UpdatesTabView: View {
    @EnvironmentObject var state: AppState

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text(state.t("App Updates", "앱 업데이트"))
                    .font(.title2.bold())
                Text(state.t(
                    "Updates verify SHA256SUMS.txt, bundle identifier, and code signature before replacing PortConduit.app in place. Your installed apps and Chrome bridge stay intact.",
                    "업데이트 전 SHA256SUMS.txt, 번들 ID, 코드 서명을 검증한 뒤 앱을 안전하게 교체합니다. 설치된 앱과 Chrome 연결 설정은 그대로 유지됩니다."
                ))
                .font(.callout)
                .foregroundStyle(.secondary)

                GroupBox {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(state.t("Installed version: \(state.appVersion)", "설치된 버전: \(state.appVersion)"))
                                    .font(.headline)
                                if let check = state.updateCheck {
                                    Text(check.updateAvailable
                                        ? state.t("New version available: \(check.latestTag)", "새 버전이 있습니다: \(check.latestTag)")
                                        : state.t("You are on the latest version (\(check.latestTag)).", "최신 버전을 사용 중입니다 (\(check.latestTag))."))
                                        .font(.callout)
                                        .foregroundColor(check.updateAvailable ? .accentColor : .green)
                                } else {
                                    Text(state.t("Click Check for Updates to query GitHub Releases.", "업데이트 확인 버튼을 눌러 최신 릴리즈를 확인하세요."))
                                        .font(.callout)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            Spacer()
                        }

                        HStack(spacing: 10) {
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

                            if let check = state.updateCheck, let url = URL(string: check.releaseURL) {
                                Button(state.t("Release Notes", "변경 내역")) {
                                    NSWorkspace.shared.open(url)
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
                }
            }
            .padding(22)
        }
    }
}

// MARK: - Advanced Tab (Power-User Containers, Runtime, Developer Tools)

struct AdvancedTabView: View {
    @EnvironmentObject var state: AppState
    @State private var newName = ""
    @State private var newPrinterMode: UIPrinterMode = .pdf
    @State private var installMode: UIInstallMode = .interactive
    @State private var containerToDelete: ContainerItem?
    @State private var extensionID = ""
    @State private var tcpTarget = "127.0.0.1:9100"

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text(state.t("Advanced & Developer Settings", "고급 및 개발자 설정"))
                    .font(.title2.bold())
                Text(state.t(
                    "Manage isolated Windows containers, inspect runtime binaries, check app updates, or configure developer options.",
                    "분리된 가상 Windows 컨테이너를 직접 만들거나, 런타임 경로·업데이트·개발자 옵션을 관리합니다."
                ))
                .font(.callout)
                .foregroundStyle(.secondary)

                // 1. Virtual Windows Containers
                GroupBox(state.t("Virtual Windows Containers (drive_c)", "가상 Windows 컨테이너 (drive_c)")) {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            TextField(
                                state.t("New isolated container name (e.g. work-app)", "새 컨테이너 이름 (예: work-app)"),
                                text: $newName
                            )
                            .textFieldStyle(.roundedBorder)
                            Picker(state.t("Printer", "프린터"), selection: $newPrinterMode) {
                                ForEach(UIPrinterMode.allCases) { m in
                                    Text(m.title(state.language)).tag(m)
                                }
                            }
                            .frame(width: 190)
                            Button(state.t("Create", "생성")) {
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
                            Text(state.t("Install mode:", "설치 방식:")).font(.caption).foregroundStyle(.secondary)
                            Picker(state.t("Install Mode", "설치 방식"), selection: $installMode) {
                                ForEach(UIInstallMode.allCases) { mode in
                                    Text(mode.title(state.language)).tag(mode)
                                }
                            }
                            .pickerStyle(.segmented)
                            .frame(width: 320)
                        }

                        if state.containers.isEmpty {
                            Text(state.t("No containers created yet.", "생성된 컨테이너가 없습니다."))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(state.containers) { container in
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(container.name).font(.callout.weight(.semibold))
                                        Text(container.driveC)
                                            .font(.caption2)
                                            .foregroundStyle(.secondary)
                                            .lineLimit(1)
                                    }
                                    Spacer()
                                    Button(state.t("Open C:", "C: 열기")) {
                                        NSWorkspace.shared.open(URL(fileURLWithPath: container.driveC))
                                    }
                                    .controlSize(.small)
                                    Button(state.t("Install .EXE…", ".EXE 설치…")) {
                                        if let url = state.pickExeFile(title: state.t("Install .exe into \(container.name)", "\(container.name)에 설치할 .exe 선택")) {
                                            let chosen = installMode
                                            Task {
                                                await state.runAction(
                                                    label: state.t("Installing \(url.lastPathComponent)...", "\(url.lastPathComponent) 설치 중..."),
                                                    arguments: ["install", url.path, "--prefix", container.name, chosen.cliFlag]
                                                )
                                            }
                                        }
                                    }
                                    .controlSize(.small)
                                    .disabled(state.isBusy)
                                    Button(role: .destructive) {
                                        containerToDelete = container
                                    } label: {
                                        Image(systemName: "trash")
                                    }
                                    .controlSize(.small)
                                    .disabled(state.isBusy)
                                }
                                .padding(.vertical, 2)
                            }
                        }
                    }
                    .padding(6)
                }

                // 2. Runtime & PDF Engine Details
                GroupBox(state.t("Runtime & PDF Engine", "런타임 및 PDF 엔진 상세")) {
                    VStack(alignment: .leading, spacing: 8) {
                        if let rt = state.runtime {
                            Text(state.t("Wine: \(rt.wineBin ?? "(not installed)")", "Wine: \(rt.wineBin ?? "(미설치)")"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text(state.t("Ghostscript: \(rt.gsBin ?? "(not installed)")", "Ghostscript: \(rt.gsBin ?? "(미설치)")"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text(state.t("Data folder: \(rt.stateRoot)", "데이터 폴더: \(rt.stateRoot)"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        HStack {
                            Button(state.t("Install / Verify WineCX", "WineCX 설치 / 확인")) {
                                Task {
                                    await state.runAction(
                                        label: state.t("Installing WineCX...", "WineCX 설치 중..."),
                                        arguments: ["runtime", "install"]
                                    )
                                }
                            }
                            .disabled(state.isBusy)

                            Button(state.t("Open Data Folder", "데이터 폴더 열기")) {
                                if let root = state.runtime?.stateRoot {
                                    NSWorkspace.shared.open(URL(fileURLWithPath: root))
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }

                // 4. Browser Bridge & TCP 9100 Developer Options
                GroupBox(state.t("Browser Bridge & TCP 9100 (Developer)", "브라우저 브릿지 및 TCP 9100 (개발자)")) {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Button(state.t("Connect Official Extension", "공식 확장 연결")) {
                                Task {
                                    await state.runAction(
                                        label: state.t("Connecting Native Messaging...", "Native Messaging 연결 중..."),
                                        arguments: ["native-host", "install"]
                                    )
                                }
                            }
                            .disabled(state.isBusy)

                            Button(state.t("Disconnect", "연결 해제")) {
                                Task {
                                    await state.runAction(
                                        label: state.t("Disconnecting Native Messaging...", "Native Messaging 연결 해제 중..."),
                                        arguments: ["native-host", "uninstall"]
                                    )
                                }
                            }
                            .disabled(state.isBusy)

                            Button(state.t("Reveal extension/", "extension/ 폴더 열기")) {
                                if let ext = ConduitCLI.resolveExtensionDir() {
                                    NSWorkspace.shared.open(ext)
                                } else {
                                    state.lastError = state.t("Could not locate extension/ directory.", "extension/ 폴더를 찾을 수 없습니다.")
                                }
                            }

                            Button(state.isHttpBridgeRunning
                                ? state.t("Stop HTTP Fallback", "HTTP 서버 중지")
                                : state.t("Start HTTP Fallback", "HTTP 서버 시작"))
                            {
                                state.toggleHttpBridge()
                            }
                        }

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
                                        label: state.t("Registering custom Extension ID...", "커스텀 확장 ID 등록 중..."),
                                        arguments: ["native-host", "install", "--extension-id", id]
                                    )
                                }
                            }
                            .disabled(state.isBusy || extensionID.trimmingCharacters(in: .whitespacesAndNewlines).count != 32)
                        }

                        HStack {
                            TextField("127.0.0.1:9100", text: $tcpTarget)
                                .textFieldStyle(.roundedBorder)
                                .frame(width: 180)
                            Button(state.t("Attach TCP 9100 Printer", "TCP 9100 프린터 연결")) {
                                let container = state.selectedPrinterContainer
                                let target = tcpTarget.trimmingCharacters(in: .whitespacesAndNewlines)
                                Task {
                                    await state.runAction(
                                        label: state.t("Attaching TCP 9100 printer...", "TCP 9100 프린터 연결 중..."),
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
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                }
            }
            .padding(22)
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
