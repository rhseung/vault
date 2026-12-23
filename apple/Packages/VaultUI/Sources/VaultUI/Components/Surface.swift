import SwiftUI

extension EnvironmentValues {
    @Entry var onGlass = false
}

extension View {
    // 유리나 반투명 재질 위에 놓이는 내용에 붙인다. 안쪽 컴포넌트의 바탕이 함께 비친다.
    public func onGlass(_ value: Bool = true) -> some View {
        environment(\.onGlass, value)
    }

    public func cardSurface(radius: Double = Tokens.Radius.card) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        return background(.surface(Tokens.Colors.card), in: shape)
            .clipShape(shape)
            .overlay(shape.strokeBorder(.surface(Tokens.Colors.separator)))
    }
}

// 컴포넌트의 바탕과 선, 흐린 글자에 쓰는 색. 유리 위에서는 바탕이 비치는 색이 되고, 가장 흐린 글자는 한 단계 진해진다.
public struct SurfaceStyle: ShapeStyle {
    let token: Token.Color

    public func resolve(in environment: EnvironmentValues) -> SwiftUI.Color {
        environment.onGlass ? token.onGlass : SwiftUI.Color(token)
    }
}

extension ShapeStyle where Self == SurfaceStyle {
    public static func surface(_ token: Token.Color) -> SurfaceStyle {
        SurfaceStyle(token: token)
    }
}

extension Token.Color {
    var onGlass: SwiftUI.Color {
        switch self {
        case Tokens.Colors.card: SwiftUI.Color(Tokens.Colors.sidebarCard)
        case Tokens.Colors.fill: SwiftUI.Color(Tokens.Colors.glassFill)
        case Tokens.Colors.separator: SwiftUI.Color(Tokens.Colors.glassSeparator)
        case Tokens.Colors.listSelection: SwiftUI.Color(Tokens.Colors.glassSelection)
        case Tokens.Colors.accent: SwiftUI.Color(Tokens.Colors.glassAccent)
        case Tokens.Colors.textTertiary: SwiftUI.Color(Tokens.Colors.textSecondary)
        case Tokens.Colors.outline: SwiftUI.Color(Tokens.Colors.text).opacity(GlassWash.outline)
        case Tokens.Colors.warningSoft: SwiftUI.Color(Tokens.Colors.warning).opacity(GlassWash.tint)
        case Tokens.Colors.dangerSoft: SwiftUI.Color(Tokens.Colors.danger).opacity(GlassWash.tint)
        case Tokens.Colors.successSoft: SwiftUI.Color(Tokens.Colors.success).opacity(GlassWash.tint)
        default: SwiftUI.Color(self)
        }
    }
}

enum GlassWash {
    static let tint = 0.14
    static let outline = 0.2
    static let itemIcon = 0.6
    static let siteIcon = 0.7
    static let selectedCard = 0.85
}

public struct Hairline: View {
    public init() {}

    public var body: some View {
        Rectangle()
            .fill(.surface(Tokens.Colors.separator))
            .frame(height: 1)
            .accessibilityHidden(true)
    }
}
