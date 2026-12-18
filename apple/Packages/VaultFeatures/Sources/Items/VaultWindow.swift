#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

// 맥 앱 본체 창. 떠 있는 사이드바, 목록, 상세 세 칸이다.
public struct VaultWindow: View {
    @Bindable private var model: ItemsModel
    private let staticRendering: Bool

    // staticRendering은 CI 스냅숏용이다. ImageRenderer가 그리지 못하는 스크롤과 입력란을 평범한 뷰로 바꾼다.
    public init(model: ItemsModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        HStack(spacing: 0) {
            VaultSidebar(model: model)
            ItemListColumn(model: model, staticRendering: staticRendering)
                .frame(width: 252)
            Rectangle()
                .fill(.token(Tokens.Colors.separator))
                .frame(width: 1)
            ItemDetailColumn(model: model, staticRendering: staticRendering)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(.token(Tokens.Colors.background))
    }
}

struct VaultSidebar: View {
    @Bindable var model: ItemsModel

    var body: some View {
        FloatingSidebar {
            Spacer().frame(height: 28)
            row("모든 항목", systemImage: "square.grid.2x2", count: model.allCount, filter: .all)
            SidebarSection("종류")
            ForEach(ItemCategory.allCases, id: \.self) { category in
                row(category.title, systemImage: category.systemImage, count: nil, filter: .category(category))
            }
            if !model.tags.isEmpty {
                SidebarSection("태그")
                ForEach(model.tags, id: \.self) { tag in
                    row(tag, systemImage: "folder", count: nil, filter: .tag(tag))
                }
            }
            Spacer(minLength: 0)
            row("휴지통", systemImage: "trash", count: model.trashCount == 0 ? nil : model.trashCount, filter: .trash)
                .padding(.bottom, Tokens.Space.listPadding)
        }
    }

    private func row(_ title: String, systemImage: String, count: Int?, filter: ItemFilter) -> some View {
        Button {
            model.filter = filter
        } label: {
            SidebarRow(title, systemImage: systemImage, count: count, selected: model.filter == filter)
        }
        .buttonStyle(.plain)
    }
}
#endif
