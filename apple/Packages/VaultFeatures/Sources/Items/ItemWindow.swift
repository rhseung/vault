#if os(macOS)
import SwiftUI
import VaultUI

// 항목 하나만 띄운 창. 메인 창과 고른 항목이 따로 놀도록 자기 모델을 갖는다.
public struct ItemWindow: View {
    private let model: ItemsModel
    private let id: String
    @State private var own: ItemsModel?

    public init(model: ItemsModel, id: String) {
        self.model = model
        self.id = id
    }

    public var body: some View {
        Group {
            if let own {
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
        .task(id: id) { own = model.window(for: id) }
    }
}
#endif
