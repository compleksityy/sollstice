import SwiftUI

@main
struct SollsticeApp: App {
    @StateObject private var app = AppState()
    @StateObject private var remote = RemoteDesktopController()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(app)
                .environmentObject(remote)
        }
    }
}
