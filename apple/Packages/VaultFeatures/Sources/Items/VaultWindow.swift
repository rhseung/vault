#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct VaultWindow: View {
    @Bindable private var model: ItemsModel
    private let staticRendering: Bool
    private let opaque: Bool
    @AppStorage("sidebarOpen") private var sidebarOpen = true

    // staticRendering은 CI 스냅숏용이다. ImageRenderer가 그리지 못하는 스크롤과 입력란을 평범한 뷰로 바꾼다.
    // opaque는 창 재질만 불투명하게 바꾼다. 실제 스크롤과 입력란을 그대로 두고 찍는 검사가 따로 켠다.
    public init(model: ItemsModel, staticRendering: Bool = false, opaque: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
        self.opaque = opaque || staticRendering
    }

    public var body: some View {
        GlassWindow(opaque: opaque, sidebarOpen: $sidebarOpen) {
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
        .failureAlert(model)
        .focusedSceneValue(\.vaultItemCopy, model.isEditing ? nil : model.selectionCopy)
    }
}
#endif
