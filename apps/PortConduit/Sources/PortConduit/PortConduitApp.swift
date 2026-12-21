import SwiftUI

extension Notification.Name {
    static let portconduitCheckForUpdates = Notification.Name("org.portconduit.checkForUpdates")
}

@main
struct PortConduitApp: App {
    @StateObject private var state = AppState()

    var body: some Scene {
        WindowGroup("PortConduit") {
            RootView()
                .environmentObject(state)
                .frame(minWidth: 780, minHeight: 560)
        }
        .windowResizability(.contentMinSize)
        .commands {
            CommandGroup(after: .appInfo) {
                Button(state.t("Check for Updates…", "업데이트 확인…")) {
                    NotificationCenter.default.post(name: .portconduitCheckForUpdates, object: nil)
                }
            }
        }
    }
}
