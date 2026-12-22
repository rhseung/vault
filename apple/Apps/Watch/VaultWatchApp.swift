import SwiftUI
import VaultUI
import WatchLink

@main
struct VaultWatchApp: App {
    @State private var link = WatchLinkModel()

    var body: some Scene {
        WindowGroup {
            NavigationStack {
                WatchHome(link: link)
            }
            .tint(.token(Tokens.Colors.accent))
            .task { link.start() }
        }
    }
}
