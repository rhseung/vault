import SwiftUI
import VaultUI

struct ItemIcon: View {
    let type: String
    let title: String
    var selected = false

    private var background: SwiftUI.Color {
        .token(selected ? Tokens.Colors.itemIconSelected : Tokens.Colors.itemIcon)
    }

    private var glyph: SwiftUI.Color {
        .token(selected ? Tokens.Colors.accentText : Tokens.Colors.itemIconGlyph)
    }

    var body: some View {
        if type == "login" {
            MonogramIcon(
                title.isEmpty ? "?" : title,
                background: background,
                foreground: glyph
            )
        } else {
            Image(systemName: Self.systemImage(type))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(glyph)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(background)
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
