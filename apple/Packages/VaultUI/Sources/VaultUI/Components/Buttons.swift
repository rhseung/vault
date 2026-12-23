import SwiftUI

public struct CapsuleButtonStyle: ButtonStyle {
    public enum Kind: Sendable {
        case primary, secondary, plain, destructive, warning
    }

    private let kind: Kind

    public init(_ kind: Kind = .secondary) {
        self.kind = kind
    }

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .capsule(kind)
            .contentShape(Capsule())
            .modifier(ButtonFade(pressed: configuration.isPressed ? 0.7 : 1))
    }
}

private struct ButtonFade: ViewModifier {
    let pressed: Double
    @Environment(\.isEnabled) private var isEnabled

    func body(content: Content) -> some View {
        content.opacity(isEnabled ? pressed : 0.4)
    }
}

extension View {
    // 버튼이 아닌 상태 표시도 버튼과 같은 캡슐로 보이게 한다.
    public func capsule(_ kind: CapsuleButtonStyle.Kind) -> some View {
        tokenFont(kind == .primary ? Tokens.Fonts.buttonStrong : Tokens.Fonts.button)
            .foregroundStyle(.token(kind.foreground))
            .labelStyle(CapsuleLabelStyle())
            .lineLimit(1)
            .padding(.horizontal, Tokens.Space.buttonHorizontal)
            .frame(height: Tokens.Size.button)
            .background(.surface(kind.background), in: Capsule())
    }
}

extension CapsuleButtonStyle.Kind {
    var foreground: Token.Color {
        switch self {
        case .primary: Tokens.Colors.onAccent
        case .secondary: Tokens.Colors.text
        case .plain: Tokens.Colors.accentText
        case .destructive: Tokens.Colors.danger
        case .warning: Tokens.Colors.warning
        }
    }

    var background: Token.Color {
        switch self {
        case .primary: Tokens.Colors.accent
        case .secondary: Tokens.Colors.fill
        case .plain: Tokens.Colors.accentSoft
        case .destructive: Tokens.Colors.dangerSoft
        case .warning: Tokens.Colors.warningSoft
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
            .frame(width: Tokens.Size.button, height: Tokens.Size.button)
            .background(filled ? AnyShapeStyle(.surface(Tokens.Colors.fill)) : AnyShapeStyle(.clear), in: Circle())
            .contentShape(Circle())
            .modifier(ButtonFade(pressed: configuration.isPressed ? 0.6 : 1))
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

extension Tokens.Size {
    public static var button: Double {
        #if os(iOS)
        controlTouch
        #else
        control
        #endif
    }
}

extension Tokens.Space {
    public static var buttonHorizontal: Double {
        #if os(iOS)
        grid * 5
        #else
        grid * 3
        #endif
    }
}

extension Tokens.Fonts {
    public static var button: Token.Font {
        #if os(iOS)
        controlTouch
        #else
        body
        #endif
    }

    public static var buttonStrong: Token.Font {
        #if os(iOS)
        controlTouchStrong
        #else
        bodyStrong
        #endif
    }
}
