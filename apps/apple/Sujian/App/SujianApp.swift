import SwiftUI

@main
struct SujianApp: App {
    @StateObject private var appModel = AppModel()

    var body: some Scene {
        WindowGroup {
            AppRootView()
                .environmentObject(appModel)
        }
        #if os(macOS)
        .defaultSize(width: 1180, height: 780)
        #endif
    }
}
