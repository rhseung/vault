#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

// 항목 하나만 띄운 창. 메인 창과 고른 항목이 따로 놀도록 자기 모델을 갖는다.
public struct ItemWindow: View {
    private let model: ItemsModel
    private let id: String
    private let lock: VaultLock
    @State private var own: ItemsModel?

    public init(model: ItemsModel, id: String, lock: VaultLock) {
        self.model = model
        self.id = id
        self.lock = lock
    }

    public var body: some View {
        Group {
            if let own, !lock.isLocked {
                ItemDetailColumn(model: own, staticRendering: false)
                    .navigationTitle(own.detail?.title ?? "")
                    .environment(\.siteIcons, .live)
                    .focusedSceneValue(\.focusedItems, own)
                    .focusedSceneValue(\.vaultItemCopy, own.isEditing ? nil : own.selectionCopy)
            } else {
                Color.clear
            }
        }
        .frame(minWidth: 420, minHeight: 360)
        .background(.token(Tokens.Colors.background))
        .task(id: id) {
            own = model.window(for: id)
            if lock.isLocked { own?.lockDown() }
        }
        .onChange(of: lock.isLocked) { _, locked in
            guard let own else { return }
            if locked {
                own.lockDown()
            } else {
                own.suspended = false
                own.reload()
            }
        }
    }
}
#endif
