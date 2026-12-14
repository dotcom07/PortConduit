import SwiftUI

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
    }
}
