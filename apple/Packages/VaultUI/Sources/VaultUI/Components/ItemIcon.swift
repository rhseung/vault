import SwiftUI
import VaultUI

public struct ItemIcon: View {
    let type: String
    let title: String
    let color: String?

    public init(type: String, title: String, color: String? = nil) {
        self.type = type
        self.title = title
        self.color = color
    }

    private var swatch: ItemSwatch {
        if let color, let swatch = ItemSwatch.all.first(where: { $0.id == color }) {
            return swatch
        }
        return .sage
    }

    public var body: some View {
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

    public static func systemImage(_ type: String) -> String {
        symbols[type] ?? "doc.text"
    }
}

public struct ItemSwatch: Identifiable, Equatable, Sendable {
    public let id: String?
    public let name: String
    public let background: Token.Color
    public let glyph: Token.Color

    public static let sage = ItemSwatch(id: nil, name: "세이지", background: Tokens.Colors.itemIcon, glyph: Tokens.Colors.itemIconGlyph)

    public static let all: [ItemSwatch] = [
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

