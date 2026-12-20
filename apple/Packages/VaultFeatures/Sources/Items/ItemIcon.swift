import SwiftUI
import VaultUI

struct ItemIcon: View {
    let type: String
    let title: String
    var color: String?
    var selected = false

    private var swatch: ItemSwatch {
        if let color, let swatch = ItemSwatch.all.first(where: { $0.id == color }) {
            return swatch
        }
        return selected ? .sageSelected : .sage
    }

    var body: some View {
        if type == "login" {
            MonogramIcon(
                title.isEmpty ? "?" : title,
                background: .token(swatch.background),
                foreground: .token(swatch.glyph)
            )
        } else {
            Image(systemName: Self.systemImage(type))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(.token(swatch.glyph))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.token(swatch.background))
                .accessibilityHidden(true)
        }
    }

    private static let symbols: [String: String] = [
        "card": "creditcard",
        "bank-account": "building.columns",
        "identity": "person.text.rectangle",
        "resident-card": "person.text.rectangle",
        "passport": "book.closed",
        "drivers-license": "car",
        "api-token": "key",
        "ssh-key": "terminal",
        "database": "cylinder",
        "env-bundle": "curlybraces",
        "software-license": "seal",
        "wifi": "wifi",
    ]

    static func systemImage(_ type: String) -> String {
        symbols[type] ?? "doc.text"
    }
}

struct ItemSwatch: Identifiable, Equatable {
    let id: String?
    let name: String
    let background: Token.Color
    let glyph: Token.Color

    static let sage = ItemSwatch(id: nil, name: "세이지", background: Tokens.Colors.itemIcon, glyph: Tokens.Colors.itemIconGlyph)
    static let sageSelected = ItemSwatch(
        id: nil,
        name: "세이지",
        background: Tokens.Colors.itemIconSelected,
        glyph: Tokens.Colors.accentText
    )

    static let all: [ItemSwatch] = [
        sage,
        ItemSwatch(id: "red", name: "빨강", background: Tokens.Colors.itemRed, glyph: Tokens.Colors.itemRedGlyph),
        ItemSwatch(id: "orange", name: "주황", background: Tokens.Colors.itemOrange, glyph: Tokens.Colors.itemOrangeGlyph),
        ItemSwatch(id: "yellow", name: "노랑", background: Tokens.Colors.itemYellow, glyph: Tokens.Colors.itemYellowGlyph),
        ItemSwatch(id: "green", name: "초록", background: Tokens.Colors.itemGreen, glyph: Tokens.Colors.itemGreenGlyph),
        ItemSwatch(id: "blue", name: "파랑", background: Tokens.Colors.itemBlue, glyph: Tokens.Colors.itemBlueGlyph),
        ItemSwatch(id: "indigo", name: "남색", background: Tokens.Colors.itemIndigo, glyph: Tokens.Colors.itemIndigoGlyph),
        ItemSwatch(id: "purple", name: "보라", background: Tokens.Colors.itemPurple, glyph: Tokens.Colors.itemPurpleGlyph),
    ]
}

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
                                RoundedRectangle(cornerRadius: Tokens.Radius.listIcon + 2, style: .continuous)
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
