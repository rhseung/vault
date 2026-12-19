import SwiftUI
import VaultUI

struct ItemIcon: View {
    let type: String
    let title: String

    var body: some View {
        if type == "login" {
            MonogramIcon(title.isEmpty ? "?" : title, background: Self.color(for: title))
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

    // 파비콘이 없을 때 쓰는 글자 아이콘. 제목이 같으면 어느 기기에서나 같은 색이 나오도록 해시 대신 글자 값을 더한다.
    static func color(for title: String) -> Color {
        let palette = [
            Color(red: 0.14, green: 0.16, blue: 0.18),
            Color(red: 0.12, green: 0.48, blue: 0.39),
            Color(red: 0.19, green: 0.42, blue: 0.78),
            Color(red: 0.55, green: 0.33, blue: 0.70),
            Color(red: 0.80, green: 0.42, blue: 0.20),
            Color(red: 0.62, green: 0.22, blue: 0.30),
        ]
        let sum = title.unicodeScalars.reduce(0) { $0 + Int($1.value) }
        return palette[sum % palette.count]
    }
}
