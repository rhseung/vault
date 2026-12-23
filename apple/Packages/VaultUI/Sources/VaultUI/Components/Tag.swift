import SwiftUI

public struct Tag: View {
    public enum Tone: Sendable {
        case neutral, accent, warning, danger, success
    }

    private let text: String
    private let tone: Tone

    public init(_ text: String, tone: Tone = .neutral) {
        self.text = text
        self.tone = tone
    }

    public var body: some View {
        Text(text)
            .tokenFont(Tokens.Fonts.label)
            .lineLimit(1)
            .foregroundStyle(.token(colors.text))
            .padding(.horizontal, Tokens.Space.listItemHorizontal)
            .frame(height: Tokens.Size.tag)
            .background(.surface(colors.background), in: Capsule())
    }

    private var colors: (text: Token.Color, background: Token.Color) {
        switch tone {
        case .neutral: (Tokens.Colors.textSecondary, Tokens.Colors.fill)
        case .accent: (Tokens.Colors.accentText, Tokens.Colors.accentSoft)
        case .warning: (Tokens.Colors.warning, Tokens.Colors.warningSoft)
        case .danger: (Tokens.Colors.danger, Tokens.Colors.dangerSoft)
        case .success: (Tokens.Colors.success, Tokens.Colors.successSoft)
        }
    }
}
