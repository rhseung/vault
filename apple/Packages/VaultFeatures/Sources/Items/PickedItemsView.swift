import SwiftUI
import VaultKit
import VaultUI

// 여러 항목을 고르면 상세 대신 보인다. 고른 항목 아이콘을 겹쳐 보이고 한꺼번에 할 동작만 둔다.
struct PickedItemsView: View {
    let model: ItemsModel

    var body: some View {
        let picked = model.items.filter { model.picked.contains($0.id) }
        VStack(spacing: Tokens.Space.sectionGap) {
            HStack(spacing: -Tokens.Space.grid * 2) {
                ForEach(picked.prefix(5)) { item in
                    ItemIcon(type: item.type, title: item.title, color: item.color, site: item.site, icon: item.icon, size: .header)
                }
            }
            Text("\(picked.count)개 항목")
                .tokenFont(Tokens.Fonts.itemTitle)
                .foregroundStyle(.token(Tokens.Colors.text))
            FlowRow(spacing: Tokens.Space.grid * 2, centered: true) {
                if model.filter == .trash {
                    Button("복원") { model.restorePicked() }
                        .buttonStyle(.capsule())
                } else {
                    let favorite = picked.allSatisfy(\.favorite)
                    Button(favorite ? "즐겨찾기 해제" : "즐겨찾기") { model.favoritePicked(!favorite) }
                        .buttonStyle(.capsule())
                    let archived = model.filter == .archive
                    Button(archived ? "보관함에서 꺼내기" : "보관") { model.archivePicked(!archived) }
                        .buttonStyle(.capsule())
                    MoveVaultMenu(model: model, label: "금고 옮기기")
                    Button("휴지통으로 옮기기") { model.trashPicked() }
                        .buttonStyle(.capsule(.destructive))
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, Tokens.Space.sectionGap * 3)
    }
}

struct MoveVaultMenu: View {
    let model: ItemsModel
    let label: String

    var body: some View {
        if !model.vaults.isEmpty {
            Menu(label) {
                if model.vault != nil {
                    Button("개인") { Task { await model.move(to: nil) } }
                }
                ForEach(model.vaults.filter { $0.id != model.vault }) { choice in
                    Button(choice.name) { Task { await model.move(to: choice.id) } }
                }
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.capsule())
            .fixedSize()
        }
    }
}
