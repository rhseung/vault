import Items
import SwiftUI

@main
struct VaultApp: App {
    var body: some Scene {
        WindowGroup {
            ItemsView()
                .frame(minWidth: 720, minHeight: 480)
        }
        .defaultSize(width: 960, height: 620)
    }
}
