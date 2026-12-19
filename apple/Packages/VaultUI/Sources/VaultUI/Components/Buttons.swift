import SwiftUI

public struct CapsuleButtonStyle: ButtonStyle {
    public enum Kind: Sendable {
        case primary, secondary, plain, destructive
    }

    private let kind: Kind

    public init(_ kind: Kind = .secondary) {
        self.kind = kind
    }

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .tokenFont(kind == .primary ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
            .foregroundStyle(foreground)
            .labelStyle(CapsuleLabelStyle())
            .padding(.horizontal, Tokens.Space.grid * 3)
            .frame(height: Tokens.Size.control)
            .background(background, in: Capsule())
            .contentShape(Capsule())
            .opacity(configuration.isPressed ? 0.7 : 1)
    }

    private var foreground: SwiftUI.Color {
        switch kind {
        case .primary: SwiftUI.Color(Tokens.Colors.onAccent)
        case .secondary: SwiftUI.Color(Tokens.Colors.text)
        case .plain: SwiftUI.Color(Tokens.Colors.accent)
        case .destructive: SwiftUI.Color(Tokens.Colors.danger)
        }
    }

    private var background: SwiftUI.Color {
        switch kind {
        case .primary: SwiftUI.Color(Tokens.Colors.accent)
        case .secondary: SwiftUI.Color(Tokens.Colors.fill)
        case .destructive: SwiftUI.Color(Tokens.Colors.danger).opacity(0.12)
        case .plain: .clear
        }
    }
}

struct CapsuleLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Tokens.Space.groupGap) {
            configuration.icon
            configuration.title
        }
    }
}

public struct IconButtonStyle: ButtonStyle {
    private let filled: Bool

    public init(filled: Bool = false) {
        self.filled = filled
    }

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .labelStyle(.iconOnly)
            .foregroundStyle(.token(Tokens.Colors.textSecondary))
            .frame(width: Tokens.Size.control, height: Tokens.Size.control)
            .background(filled ? SwiftUI.Color(Tokens.Colors.fill) : .clear, in: Circle())
            .contentShape(Circle())
            .opacity(configuration.isPressed ? 0.6 : 1)
    }
}

extension ButtonStyle where Self == CapsuleButtonStyle {
    public static func capsule(_ kind: CapsuleButtonStyle.Kind = .secondary) -> CapsuleButtonStyle {
        CapsuleButtonStyle(kind)
    }
}

extension ButtonStyle where Self == IconButtonStyle {
    public static var icon: IconButtonStyle { IconButtonStyle() }
}
