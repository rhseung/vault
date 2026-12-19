import Items
import SwiftUI
import VaultKit
import VaultUI

@main
struct VaultApp: App {
    @State private var lock = VaultLock()
    @State private var model = ItemsModel(
        engine: VaultEngine(device: DeviceName.current),
        copier: { text, concealed in Clipboard.shared.copy(text, concealed: concealed) }
    )
    @AppStorage("showsMenuBarExtra") private var showsMenuBarExtra = true

    var body: some Scene {
        Window("Vault", id: "main") {
            VaultRoot(model: model, lock: lock)
        }
        .defaultSize(width: Tokens.Size.windowWidth, height: Tokens.Size.windowHeight)
        .windowStyle(.hiddenTitleBar)
        .commands { VaultCopyCommands() }

        MenuBarExtra("Vault", systemImage: "lock.rectangle.stack", isInserted: $showsMenuBarExtra) {
            VaultMenuBarContent(model: model, lock: lock)
        }
        .menuBarExtraStyle(.window)

        Settings {
            VaultSettings(lock: lock)
        }
    }
}

// 기기 목록에서 이 맥을 가리키는 고정 아이디. 처음 실행할 때 만들어 둔다.
enum DeviceName {
    static var current: String {
        let key = "deviceID"
        if let id = UserDefaults.standard.string(forKey: key) { return id }
        let id = UUID().uuidString.lowercased()
        UserDefaults.standard.set(id, forKey: key)
        return id
    }
}
