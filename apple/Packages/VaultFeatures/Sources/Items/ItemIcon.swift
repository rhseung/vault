import SwiftUI
import VaultUI

struct ItemIcon: View {
    let type: String
    let title: String

    var body: some View {
        if type == "login" {
            MonogramIcon(
                title.isEmpty ? "?" : title,
                background: .token(Tokens.Colors.fill),
                foreground: .token(Tokens.Colors.textSecondary)
            )
        } else {
            Image(systemName: Self.systemImage(type))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.token(Tokens.Colors.fill))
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
