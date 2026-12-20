import SwiftUI
import VaultUI

struct ItemColorButton: View {
    let model: ItemsModel
    let detail: ItemDetail
    @State private var picking = false

    var body: some View {
        Button {
            picking = true
        } label: {
            icon(detail.color)
        }
        .buttonStyle(.plain)
        .disabled(detail.trashedMs != nil)
        .accessibilityLabel("아이콘 색")
        .popover(isPresented: $picking, arrowEdge: .bottom) {
            ItemColorPalette(type: detail.type, title: detail.title, current: detail.color) { color in
                picking = false
                model.paint(color)
            }
        }
    }

    private func icon(_ color: String?) -> some View {
        ItemIcon(type: detail.type, title: detail.title, color: color)
            .frame(width: 40, height: 40)
            .clipShape(RoundedRectangle(cornerRadius: Tokens.Radius.field, style: .continuous))
    }
}

struct ItemColorPalette: View {
    let type: String
    let title: String
    let current: String?
    let pick: (String?) -> Void

    private static let columns = Array(repeating: GridItem(.fixed(28), spacing: Tokens.Space.grid * 2), count: 4)

    var body: some View {
        LazyVGrid(columns: Self.columns, spacing: Tokens.Space.grid * 2) {
            ForEach(ItemSwatch.all) { swatch in
                Button {
                    pick(swatch.id)
                } label: {
                    ItemIcon(type: type, title: title, color: swatch.id)
                        .frame(width: 28, height: 28)
                        .clipShape(RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous))
                        .overlay {
                            if swatch.id == current {
                                RoundedRectangle(cornerRadius: Tokens.Radius.listIcon + 3, style: .continuous)
                                    .strokeBorder(.token(Tokens.Colors.accent), lineWidth: 2)
                                    .padding(-3)
                            }
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(swatch.name)
                .accessibilityAddTraits(swatch.id == current ? .isSelected : [])
            }
        }
        .padding(Tokens.Space.grid * 3)
    }
}
