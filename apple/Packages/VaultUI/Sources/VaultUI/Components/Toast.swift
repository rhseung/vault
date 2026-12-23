import SwiftUI

public struct Toast<Trailing: View>: View {
    private let message: String
    private let trailing: Trailing

    public init(_ message: String, @ViewBuilder trailing: () -> Trailing) {
        self.message = message
        self.trailing = trailing()
    }

    public var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal + 2) {
            VaultGlyph()
                .frame(width: 16, height: 16)
                .foregroundStyle(.token(Tokens.Colors.accent))
            Text(message)
                .tokenFont(Tokens.Fonts.body)
                .foregroundStyle(.token(Tokens.Colors.text))
            trailing
                .tokenFont(Tokens.Fonts.body)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
        }
        .lineLimit(1)
        .padding(.horizontal, Tokens.Space.rowLeading)
        .frame(height: Tokens.Size.toast)
        .onGlass()
        .glassEffect(.regular, in: Capsule())
        .accessibilityElement(children: .combine)
    }
}

extension Toast where Trailing == EmptyView {
    public init(_ message: String) {
        self.init(message) { EmptyView() }
    }
}
