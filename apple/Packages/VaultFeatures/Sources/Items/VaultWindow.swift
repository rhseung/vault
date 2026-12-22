#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct VaultWindow: View {
    @Bindable private var model: ItemsModel
    private let staticRendering: Bool
    @AppStorage("sidebarOpen") private var sidebarOpen = true

    // staticRendering은 CI 스냅숏용이다. ImageRenderer가 그리지 못하는 스크롤과 입력란을 평범한 뷰로 바꾼다.
    public init(model: ItemsModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        GlassWindow(opaque: staticRendering, sidebarOpen: $sidebarOpen) {
            VaultSidebar(model: model)
        } toolbar: {
            if model.filter != .atRisk {
                ItemListToolbar(model: model, staticRendering: staticRendering)
                    .padding(.leading, sidebarOpen ? 0 : Tokens.Size.panelInset)
            }
        } content: {
            if model.filter == .atRisk {
                SecurityView(model: model, staticRendering: staticRendering)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                HStack(spacing: 0) {
                    ItemListColumn(model: model, staticRendering: staticRendering)
                        .frame(width: ItemListColumn.width)
                    Rectangle()
                        .fill(.token(Tokens.Colors.separator))
                        .frame(width: 1)
                    ItemDetailColumn(model: model, staticRendering: staticRendering)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        }
        .sheet(item: $model.importReview) { review in
            ImportReviewSheet(model: model, review: review) { model.importReview = nil }
        }
        .focusedSceneValue(\.vaultItemCopy, model.isEditing ? nil : model.selectionCopy)
    }
}
#endif
