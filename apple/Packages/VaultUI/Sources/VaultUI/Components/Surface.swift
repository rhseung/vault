import SwiftUI

extension EnvironmentValues {
    // 유리 위의 카드는 불투명하면 유리를 가리므로 비치는 색으로 바꾼다.
    @Entry var cardsOnGlass = false
}

extension View {
    public func cardSurface(radius: Double = Tokens.Radius.card) -> some View {
        modifier(CardSurface(radius: radius))
    }
}

private struct CardSurface: ViewModifier {
    let radius: Double
    @Environment(\.cardsOnGlass) private var onGlass

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        content
            .background(.token(onGlass ? Tokens.Colors.sidebarCard : Tokens.Colors.card), in: shape)
            .clipShape(shape)
            .overlay(shape.strokeBorder(.token(onGlass ? Tokens.Colors.sidebarCardEdge : Tokens.Colors.separator)))
    }
}

public struct Hairline: View {
    public init() {}

    public var body: some View {
        Rectangle()
            .fill(.token(Tokens.Colors.separator))
            .frame(height: 1)
            .accessibilityHidden(true)
    }
}
