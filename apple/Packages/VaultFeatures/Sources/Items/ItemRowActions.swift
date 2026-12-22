#if os(macOS)
import SwiftUI
import VaultKit

// 목록 줄의 우클릭 메뉴와 끌기. 우클릭한 줄이 고른 묶음 안이면 묶음 전체에 한다.
struct ItemRowActions: ViewModifier {
    let model: ItemsModel
    let item: ItemSummary
    let enabled: Bool
    @Environment(\.openWindow) private var openWindow

    func body(content: Content) -> some View {
        if enabled {
            content
                .draggable(model.dragged(item.id))
                .contextMenu { menu }
        } else {
            content
        }
    }

    @ViewBuilder
    private var menu: some View {
        let trashed = model.filter == .trash
        if !model.picked.contains(item.id) || model.picked.count < 2 {
            Button("새 창에서 열기") { openWindow(id: "item", value: model.windowKey(item.id)) }
            Divider()
        }
        if trashed {
            Button("복원") { act { model.restorePicked() } }
        } else {
            Button(item.favorite ? "즐겨찾기 해제" : "즐겨찾기") { act { model.favoritePicked(!item.favorite) } }
            if !model.picked.contains(item.id) || model.picked.count < 2 {
                Button("복제") {
                    model.target(item.id)
                    Task { await model.duplicate() }
                }
            }
            Button(model.filter == .archive ? "보관함에서 꺼내기" : "보관") { act { model.archivePicked(model.filter != .archive) } }
            Divider()
            Button("휴지통으로 옮기기", role: .destructive) { act { model.trashPicked() } }
        }
    }

    private func act(_ body: () -> Void) {
        model.target(item.id)
        body()
    }
}
#endif
